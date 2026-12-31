//! 100% Pure-Rust EPUB 2.0 & 3.0 Library Shelf & Paginated Reader (`browso://epub`).
//! Zero HTML, zero JavaScript, zero WebView2 — parses `.epub` archives via `zip_rs` + `epub_engine`
//! and paints both the bookshelf (with real extracted cover art) and full interactive reader
//! (single/two-page spread, Georgia/Segoe/Consolas typography, TOC, full-text search, bookmarks,
//! progress persistence, keyboard + click pagination) directly onto Browso's native `Canvas`.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_SPACE, VIRTUAL_KEY};

use crate::epub_engine::{Block, EpubBook, SearchHit};

use super::ui::{inset, op};
use super::*;

// Library actions
pub const OP_OPEN_EPUB: u8 = 0;
pub const OP_READ: u8 = 1;
pub const OP_REMOVE: u8 = 2;

// Reader toolbar / navigation actions
pub const OP_BACK_LIB: u8 = 10;
pub const OP_PREV: u8 = 11;
pub const OP_NEXT: u8 = 12;
pub const OP_SPREAD: u8 = 13;
pub const OP_FONT_FACE: u8 = 14;
pub const OP_FONT_DOWN: u8 = 15;
pub const OP_FONT_UP: u8 = 16;
pub const OP_SPACING: u8 = 17;
pub const OP_TOGGLE_TOC: u8 = 18;
pub const OP_TOGGLE_MARKS: u8 = 19;
pub const OP_ADD_MARK: u8 = 20;
pub const OP_OPEN_SEARCH: u8 = 21;
pub const OP_CLOSE_DRAWER: u8 = 22;
pub const OP_JUMP_CH: u8 = 23;
pub const OP_JUMP_MARK: u8 = 24;
pub const OP_DEL_MARK: u8 = 25;
pub const OP_SCRUB: u8 = 26;
pub const OP_DRAWER_UP: u8 = 27;
pub const OP_DRAWER_DOWN: u8 = 28;
pub const OP_CLIP_NOTES: u8 = 29;

const COVER_PALETTES: [(u32, u32); 6] = [
    (0x2563eb, 0x38bdf8),
    (0x7c3aed, 0xa78bfa),
    (0x059669, 0x34d399),
    (0xb45309, 0xfbbf24),
    (0xbe123c, 0xfb7185),
    (0x334155, 0x64748b),
];

const FONT_FACES: [(&str, &str); 3] = [
    ("Georgia", "Serif"),
    ("Segoe UI", "Sans"),
    ("Consolas", "Mono"),
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EpubBookmark {
    pub chapter: usize,
    pub page: usize,
    pub label: String,
    pub snippet: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EpubItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    /// Relative path inside `<dir>/epub_books/`, e.g. `1a2b3c.epub`.
    pub rel_path: String,
    #[serde(default)]
    pub cover_rel: Option<String>,
    #[serde(default)]
    pub file_size: u64,
    #[serde(default)]
    pub added_at: u64,
    #[serde(default)]
    pub palette: usize,
    #[serde(default)]
    pub chapter: usize,
    #[serde(default)]
    pub page: usize,
    #[serde(default)]
    pub progress_pct: u8,
    #[serde(default)]
    pub bookmarks: Vec<EpubBookmark>,
}

impl EpubItem {
    #[cfg(test)]
    pub fn pretty_title(stem: &str) -> String {
        let cleaned: String = stem
            .replace(['_', '.'], " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if cleaned.is_empty() { "Untitled Book".into() } else { cleaned }
    }

    pub fn size_label(&self) -> String {
        if self.file_size >= 1_048_576 {
            format!("{:.1} MB", self.file_size as f64 / 1_048_576.0)
        } else if self.file_size >= 1024 {
            format!("{} KB", self.file_size / 1024)
        } else {
            format!("{} B", self.file_size)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Drawer {
    None,
    Toc,
    Marks,
    Search,
}

struct PlacedBlock {
    kind: Block,
    y: i32,
    h: i32,
}

struct PageLayout {
    blocks: Vec<PlacedBlock>,
}

pub struct EpubReaderState {
    pub book_id: String,
    pub book: EpubBook,
    pub chapter: usize,
    pub page: usize,
    pub spread: bool,
    pub font_idx: usize,   // 0=Georgia, 1=Segoe UI, 2=Consolas
    pub font_px: i32,      // 14..=30
    pub spacing: u8,       // 0=Compact, 1=Normal, 2=Relaxed
    pub drawer: Drawer,
    pub drawer_scroll: usize,
    pub search_query: String,
    pub search_hits: Vec<SearchHit>,
    // Cached pagination for current (chapter, col_w, col_h, font_idx, font_px, spacing, dpi)
    pub(super) cache_key: (usize, i32, i32, usize, i32, u8, i32),
    pages: Vec<PageLayout>,
}

impl EpubReaderState {
    pub(super) fn current_clip_payload(&self) -> notes_clip::ClipPayload {
        let ch_title = self.book.chapters.get(self.chapter).map(|c| c.title.clone()).unwrap_or_default();
        let mut excerpt = String::new();
        if let Some(p) = self.pages.get(self.page) {
            for b in &p.blocks {
                let piece = match &b.kind {
                    Block::Para(s) | Block::Heading(_, s) | Block::Quote(s) | Block::ListItem(_, s) => s.as_str(),
                    Block::Rule => continue,
                };
                if !piece.trim().is_empty() {
                    if !excerpt.is_empty() {
                        excerpt.push(' ');
                    }
                    excerpt.push_str(piece.trim());
                    if excerpt.chars().count() >= 420 {
                        break;
                    }
                }
            }
        }
        let text: String = excerpt.chars().take(420).collect();
        let source_url = if ch_title.is_empty() {
            format!("p.{}", self.page + 1)
        } else {
            format!("{ch_title} · p.{}", self.page + 1)
        };
        notes_clip::ClipPayload {
            text,
            source_title: self.book.meta.title.clone(),
            source_url,
            kind: "EPUB",
        }
    }
}

struct ReaderFonts {
    body: Font,
    quote: Font,
    h1: Font,
    h2: Font,
    h3: Font,
}

impl ReaderFonts {
    fn new(font_idx: usize, body_px: i32) -> Self {
        let face = FONT_FACES[font_idx.min(FONT_FACES.len() - 1)].0;
        Self {
            body: Font::with_face(face, body_px, 400, false),
            quote: Font::with_face(face, body_px, 400, true),
            h1: Font::with_face(face, (body_px * 155) / 100, 700, false),
            h2: Font::with_face(face, (body_px * 130) / 100, 700, false),
            h3: Font::with_face(face, (body_px * 112) / 100, 600, false),
        }
    }
}

fn stable_id(path: &Path) -> String {
    let mut h = DefaultHasher::new();
    path.to_string_lossy().to_ascii_lowercase().hash(&mut h);
    format!("{:012x}", h.finish() & 0xffff_ffff_ffff)
}

fn paginate_chapter(
    c: &Canvas,
    blocks: &[Block],
    col_w: i32,
    col_h: i32,
    rf: &ReaderFonts,
    gap_scale: f32,
    s: impl Fn(i32) -> i32,
) -> Vec<PageLayout> {
    let mut pages = Vec::new();
    let mut cur = Vec::new();
    let mut y = 0i32;

    let measure = |b: &Block| -> (i32, i32, i32) {
        // returns (top_space, content_height, bottom_space)
        match b {
            Block::Heading(1, txt) => (s(8), c.para_height(txt, col_w, &rf.h1), (s(16) as f32 * gap_scale) as i32),
            Block::Heading(2, txt) => (s(10), c.para_height(txt, col_w, &rf.h2), (s(12) as f32 * gap_scale) as i32),
            Block::Heading(_, txt) => (s(8), c.para_height(txt, col_w, &rf.h3), (s(10) as f32 * gap_scale) as i32),
            Block::Para(txt) => (0, c.para_height(txt, col_w, &rf.body), (s(12) as f32 * gap_scale) as i32),
            Block::Quote(txt) => {
                let qw = (col_w - s(24)).max(s(80));
                (s(4), c.para_height(txt, qw, &rf.quote), (s(14) as f32 * gap_scale) as i32)
            }
            Block::ListItem(_, txt) => {
                let lw = (col_w - s(22)).max(s(80));
                (0, c.para_height(txt, lw, &rf.body), (s(8) as f32 * gap_scale) as i32)
            }
            Block::Rule => (s(10), s(2), s(14)),
        }
    };

    for (bi, blk) in blocks.iter().enumerate() {
        let (top_sp, bh, bot_sp) = measure(blk);
        // Handle oversized single paragraph, quote, or list item by splitting cleanly at word boundaries
        let split_info = match blk {
            Block::Para(txt) if bh > col_h => Some((txt, col_w, &rf.body, 0u8)),
            Block::Quote(txt) if bh > col_h => Some((txt, (col_w - s(24)).max(s(80)), &rf.quote, 1u8)),
            Block::ListItem(_, txt) if bh > col_h => Some((txt, (col_w - s(22)).max(s(80)), &rf.body, 2u8)),
            _ => None,
        };
        if let Some((txt, mw, font, kind_tag)) = split_info {
            let wrap = |chunk: String, first_part: bool| match kind_tag {
                1 => Block::Quote(chunk),
                2 => Block::ListItem(if first_part { "•".into() } else { String::new() }, chunk),
                _ => Block::Para(chunk),
            };
            let mut chunk = String::new();
            let mut first_part = true;
            for word in txt.split_whitespace() {
                let cand = if chunk.is_empty() { word.to_string() } else { format!("{chunk} {word}") };
                let ch = c.para_height(&cand, mw, font);
                if y + ch > col_h && !chunk.is_empty() {
                    let used = c.para_height(&chunk, mw, font);
                    cur.push(PlacedBlock { kind: wrap(std::mem::take(&mut chunk), first_part), y, h: used });
                    first_part = false;
                    pages.push(PageLayout { blocks: std::mem::take(&mut cur) });
                    y = 0;
                    chunk = word.to_string();
                } else {
                    chunk = cand;
                }
            }
            if !chunk.is_empty() {
                let used = c.para_height(&chunk, mw, font);
                cur.push(PlacedBlock { kind: wrap(chunk, first_part), y, h: used });
                y += used + bot_sp;
            }
            continue;
        }

        let need_top = if y == 0 { 0 } else { top_sp };
        // Keep headings attached to their following paragraph/list item (no orphan headings!)
        let keep_next = if matches!(blk, Block::Heading(..)) {
            blocks.get(bi + 1).map(|nb| {
                let (nt, nh, _) = measure(nb);
                nt + nh.min(col_h / 3)
            }).unwrap_or(0)
        } else {
            0
        };
        if y > 0 && y + need_top + bh + keep_next > col_h {
            pages.push(PageLayout { blocks: std::mem::take(&mut cur) });
            y = 0;
        }
        let place_y = if y == 0 { 0 } else { y + top_sp };
        cur.push(PlacedBlock { kind: blk.clone(), y: place_y, h: bh });
        y = place_y + bh + bot_sp;
    }

    if !cur.is_empty() || pages.is_empty() {
        pages.push(PageLayout { blocks: cur });
    }
    pages
}

impl App {
    pub(super) fn load_epub_lib(&mut self) {
        self.epub_lib = load::<Vec<EpubItem>>(&self.dir, "epub_library.json").unwrap_or_default();
        self.epub_covers.clear();
        for item in &self.epub_lib {
            if let Some(rel) = &item.cover_rel {
                let p = self.dir.join("epub_books").join(rel);
                if let Ok(bytes) = std::fs::read(&p) {
                    if let Some(img) = Image::from_bytes(&bytes) {
                        self.epub_covers.insert(item.id.clone(), Rc::new(img));
                    }
                }
            }
        }
    }

    pub(super) fn save_epub_lib(&self) {
        if !self.private {
            store::save_async(&self.dir, "epub_library.json", &self.epub_lib);
        }
    }

    pub(super) fn epub_books_dir(&self) -> std::path::PathBuf {
        let d = self.dir.join("epub_books");
        let _ = std::fs::create_dir_all(&d);
        d
    }

    pub(super) fn add_and_open_epub(&mut self, src: &Path) {
        if !src.exists() {
            self.modals.push(Modal::Msg(format!("EPUB file not found:\n{}", src.display())));
            return;
        }
        let raw_bytes = match std::fs::read(src) {
            Ok(b) => b,
            Err(e) => {
                self.modals.push(Modal::Msg(format!("Could not read EPUB:\n{e}")));
                return;
            }
        };
        let fallback = src.file_stem().and_then(|s| s.to_str()).unwrap_or("Book");
        let book = match EpubBook::open_bytes(raw_bytes.clone(), fallback) {
            Ok(b) => b,
            Err(e) => {
                self.modals.push(Modal::Msg(format!("Invalid EPUB file:\n{e}")));
                return;
            }
        };

        let books_dir = self.epub_books_dir();
        let id = stable_id(src);
        let rel_path = format!("{id}.epub");
        let dest = books_dir.join(&rel_path);
        if let Err(e) = std::fs::write(&dest, &raw_bytes) {
            self.modals.push(Modal::Msg(format!("Could not save EPUB to library:\n{e}")));
            return;
        }

        let cover_rel = if let Some(cb) = &book.cover_bytes {
            let cname = format!("{id}.cover");
            if std::fs::write(books_dir.join(&cname), cb).is_ok() {
                if let Some(img) = Image::from_bytes(cb) {
                    self.epub_covers.insert(id.clone(), Rc::new(img));
                }
                Some(cname)
            } else {
                None
            }
        } else {
            None
        };

        let prev = self.epub_lib.iter().find(|b| b.id == id).cloned();
        let pal_idx = usize::from_str_radix(&id[..2], 16).unwrap_or(0) % COVER_PALETTES.len();
        let item = EpubItem {
            id: id.clone(),
            title: book.meta.title.clone(),
            author: book.meta.author.clone(),
            rel_path,
            cover_rel,
            file_size: raw_bytes.len() as u64,
            added_at: now(),
            palette: pal_idx,
            chapter: prev.as_ref().map_or(0, |p| p.chapter.min(book.chapters.len().saturating_sub(1))),
            page: prev.as_ref().map_or(0, |p| p.page),
            progress_pct: prev.as_ref().map_or(0, |p| p.progress_pct),
            bookmarks: prev.map_or_else(Vec::new, |p| p.bookmarks),
        };
        let start_ch = item.chapter;
        let start_pg = item.page;
        self.epub_lib.retain(|b| b.id != id);
        self.epub_lib.insert(0, item);
        self.save_epub_lib();

        self.cur().page = Page::Epub;
        self.epub_reader = Some(EpubReaderState {
            book_id: id,
            book,
            chapter: start_ch,
            page: start_pg,
            spread: self.set.epub_spread,
            font_idx: (self.set.epub_font as usize).min(FONT_FACES.len() - 1),
            font_px: EPUB_SIZES.get(self.set.epub_size as usize).copied().unwrap_or(19),
            spacing: self.set.epub_spacing.min(2),
            drawer: Drawer::None,
            drawer_scroll: 0,
            search_query: String::new(),
            search_hits: Vec::new(),
            cache_key: (usize::MAX, 0, 0, 0, 0, 0, 0),
            pages: Vec::new(),
        });
        self.scroll = 0;
        self.focus_content();
    }

    pub(super) fn open_epub_by_index(&mut self, idx: usize) {
        let Some(item) = self.epub_lib.get(idx).cloned() else { return };
        let path = self.dir.join("epub_books").join(&item.rel_path);
        if !path.exists() {
            self.modals.push(Modal::Msg("This book file is missing from the library cache.".into()));
            return;
        }
        match EpubBook::open_path(&path) {
            Ok(book) => {
                // Backfill author/title/cover from real EPUB metadata if missing
                if let Some(m) = self.epub_lib.get_mut(idx) {
                    m.title = book.meta.title.clone();
                    m.author = book.meta.author.clone();
                    if m.cover_rel.is_none() {
                        if let Some(cb) = &book.cover_bytes {
                            let cname = format!("{}.cover", m.id);
                            if std::fs::write(self.dir.join("epub_books").join(&cname), cb).is_ok() {
                                if let Some(img) = Image::from_bytes(cb) {
                                    self.epub_covers.insert(m.id.clone(), Rc::new(img));
                                }
                                m.cover_rel = Some(cname);
                            }
                        }
                    }
                    self.save_epub_lib();
                }
                let ch = item.chapter.min(book.chapters.len().saturating_sub(1));
                self.epub_reader = Some(EpubReaderState {
                    book_id: item.id,
                    book,
                    chapter: ch,
                    page: item.page,
                    spread: self.set.epub_spread,
                    font_idx: (self.set.epub_font as usize).min(FONT_FACES.len() - 1),
                    font_px: EPUB_SIZES.get(self.set.epub_size as usize).copied().unwrap_or(19),
                    spacing: self.set.epub_spacing.min(2),
                    drawer: Drawer::None,
                    drawer_scroll: 0,
                    search_query: String::new(),
                    search_hits: Vec::new(),
                    cache_key: (usize::MAX, 0, 0, 0, 0, 0, 0),
                    pages: Vec::new(),
                });
                self.scroll = 0;
            }
            Err(e) => {
                self.modals.push(Modal::Msg(format!("Could not open EPUB:\n{e}")));
            }
        }
    }

    pub(super) fn epub_save_progress(&mut self) {
        let Some(r) = &self.epub_reader else { return };
        let total_ch = r.book.chapters.len().max(1);
        let pages_in_ch = r.pages.len().max(1);
        let frac = (r.chapter as f64 + (r.page as f64 + 1.0) / pages_in_ch as f64) / total_ch as f64;
        let pct = (frac * 100.0).round().clamp(0.0, 100.0) as u8;
        let (bid, ch, pg) = (r.book_id.clone(), r.chapter, r.page);
        if let Some(item) = self.epub_lib.iter_mut().find(|b| b.id == bid) {
            if item.chapter != ch || item.page != pg || item.progress_pct != pct {
                item.chapter = ch;
                item.page = pg;
                item.progress_pct = pct;
                self.save_epub_lib();
            }
        }
    }

    pub(super) fn epub_turn(&mut self, forward: bool) {
        let Some(r) = self.epub_reader.as_mut() else { return };
        let step = if r.spread { 2 } else { 1 };
        let n_pages = r.pages.len().max(1);
        if forward {
            if r.page + step < n_pages {
                r.page += step;
            } else if r.chapter + 1 < r.book.chapters.len() {
                r.chapter += 1;
                r.page = 0;
                r.cache_key.0 = usize::MAX;
            }
        } else if r.page >= step {
            r.page -= step;
        } else if r.page > 0 {
            r.page = 0;
        } else if r.chapter > 0 {
            r.chapter -= 1;
            r.page = usize::MAX; // clamp to last page after next layout
            r.cache_key.0 = usize::MAX;
        }
        self.epub_save_progress();
    }

    pub(super) fn epub_search_run(&mut self, query: &str) {
        let Some(r) = self.epub_reader.as_mut() else { return };
        r.search_query = query.trim().to_string();
        r.search_hits = r.book.search(&r.search_query, 30);
        r.drawer = Drawer::Search;
    }

    pub(super) fn epub_wheel(&mut self, delta: i32) -> bool {
        if self.cur().page != Page::Epub || self.epub_reader.is_none() {
            return false;
        }
        let drawer_open = self.epub_reader.as_ref().is_some_and(|r| r.drawer != Drawer::None);
        if drawer_open {
            let max_i = self.epub_reader.as_ref().map_or(0, |r| match r.drawer {
                Drawer::Toc => r.book.toc.len().saturating_sub(1),
                Drawer::Search => r.search_hits.len().saturating_sub(1),
                Drawer::Marks => self.epub_lib.iter().find(|b| b.id == r.book_id).map_or(0, |b| b.bookmarks.len().saturating_sub(1)),
                Drawer::None => 0,
            });
            if let Some(r) = self.epub_reader.as_mut() {
                if delta < 0 {
                    r.drawer_scroll = (r.drawer_scroll + 3).min(max_i);
                } else if delta > 0 {
                    r.drawer_scroll = r.drawer_scroll.saturating_sub(3);
                }
            }
            true
        } else {
            if delta < 0 {
                self.epub_turn(true);
            } else if delta > 0 {
                self.epub_turn(false);
            }
            true
        }
    }

    pub(super) fn epub_key(&mut self, vk: u16) -> bool {
        if self.cur().page != Page::Epub || self.epub_reader.is_none() {
            return false;
        }
        let drawer_open = self.epub_reader.as_ref().is_some_and(|r| r.drawer != Drawer::None);
        if drawer_open {
            let max_toc = self.epub_reader.as_ref().map_or(0, |r| match r.drawer {
                Drawer::Toc => r.book.toc.len().saturating_sub(1),
                Drawer::Search => r.search_hits.len().saturating_sub(1),
                Drawer::Marks => self.epub_lib.iter().find(|b| b.id == r.book_id).map_or(0, |b| b.bookmarks.len().saturating_sub(1)),
                Drawer::None => 0,
            });
            let Some(r) = self.epub_reader.as_mut() else { return false };
            return match VIRTUAL_KEY(vk) {
                windows::Win32::UI::Input::KeyboardAndMouse::VK_DOWN => {
                    r.drawer_scroll = (r.drawer_scroll + 2).min(max_toc);
                    true
                }
                windows::Win32::UI::Input::KeyboardAndMouse::VK_UP => {
                    r.drawer_scroll = r.drawer_scroll.saturating_sub(2);
                    true
                }
                VK_NEXT => {
                    r.drawer_scroll = (r.drawer_scroll + 8).min(max_toc);
                    true
                }
                VK_PRIOR => {
                    r.drawer_scroll = r.drawer_scroll.saturating_sub(8);
                    true
                }
                _ => false,
            };
        }
        match VIRTUAL_KEY(vk) {
            VK_RIGHT | VK_NEXT | VK_SPACE => {
                self.epub_turn(true);
                true
            }
            VK_LEFT | VK_PRIOR => {
                self.epub_turn(false);
                true
            }
            _ => false,
        }
    }

    pub(super) fn epub_act(&mut self, op: u8, idx: usize) {
        match op {
            OP_OPEN_EPUB => {
                if let Some(p) = crate::pick_epub_file(self.hwnd) {
                    self.add_and_open_epub(&p);
                }
            }
            OP_READ => self.open_epub_by_index(idx),
            OP_REMOVE => {
                if idx < self.epub_lib.len() {
                    let removed = self.epub_lib.remove(idx);
                    self.epub_covers.remove(&removed.id);
                    let d = self.dir.join("epub_books");
                    let _ = std::fs::remove_file(d.join(&removed.rel_path));
                    if let Some(c) = removed.cover_rel {
                        let _ = std::fs::remove_file(d.join(c));
                    }
                    self.save_epub_lib();
                }
            }
            OP_BACK_LIB => {
                self.epub_save_progress();
                self.epub_reader = None;
                self.scroll = 0;
            }
            OP_PREV => self.epub_turn(false),
            OP_NEXT => self.epub_turn(true),
            OP_SPREAD => {
                if let Some(r) = self.epub_reader.as_mut() {
                    r.spread = !r.spread;
                    r.cache_key.0 = usize::MAX;
                }
            }
            OP_FONT_FACE => {
                if let Some(r) = self.epub_reader.as_mut() {
                    r.font_idx = (r.font_idx + 1) % FONT_FACES.len();
                    r.cache_key.0 = usize::MAX;
                }
            }
            OP_FONT_DOWN => {
                if let Some(r) = self.epub_reader.as_mut() {
                    r.font_px = (r.font_px - 2).max(14);
                    r.cache_key.0 = usize::MAX;
                }
            }
            OP_FONT_UP => {
                if let Some(r) = self.epub_reader.as_mut() {
                    r.font_px = (r.font_px + 2).min(30);
                    r.cache_key.0 = usize::MAX;
                }
            }
            OP_SPACING => {
                if let Some(r) = self.epub_reader.as_mut() {
                    r.spacing = (r.spacing + 1) % 3;
                    r.cache_key.0 = usize::MAX;
                }
            }
            OP_TOGGLE_TOC => {
                if let Some(r) = self.epub_reader.as_mut() {
                    r.drawer = if r.drawer == Drawer::Toc { Drawer::None } else { Drawer::Toc };
                    r.drawer_scroll = 0;
                }
            }
            OP_TOGGLE_MARKS => {
                if let Some(r) = self.epub_reader.as_mut() {
                    r.drawer = if r.drawer == Drawer::Marks { Drawer::None } else { Drawer::Marks };
                    r.drawer_scroll = 0;
                }
            }
            OP_DRAWER_UP => {
                if let Some(r) = self.epub_reader.as_mut() {
                    r.drawer_scroll = r.drawer_scroll.saturating_sub(6);
                }
            }
            OP_DRAWER_DOWN => {
                if let Some(r) = self.epub_reader.as_mut() {
                    let max_i = match r.drawer {
                        Drawer::Toc => r.book.toc.len().saturating_sub(4),
                        Drawer::Search => r.search_hits.len().saturating_sub(2),
                        Drawer::Marks => self.epub_lib.iter().find(|b| b.id == r.book_id).map_or(0, |b| b.bookmarks.len().saturating_sub(2)),
                        Drawer::None => 0,
                    };
                    r.drawer_scroll = (r.drawer_scroll + 6).min(max_i);
                }
            }
            OP_ADD_MARK => {
                if let Some(r) = self.epub_reader.as_ref() {
                    let ch = r.chapter;
                    let pg = r.page;
                    let ch_title = r.book.chapters.get(ch).map(|c| c.title.clone()).unwrap_or_default();
                    let snippet = r.pages.get(pg).and_then(|p| {
                        p.blocks.iter().find_map(|b| match &b.kind {
                            Block::Para(s) | Block::Heading(_, s) | Block::Quote(s) | Block::ListItem(_, s) => {
                                Some(s.chars().take(72).collect::<String>())
                            }
                            Block::Rule => None,
                        })
                    }).unwrap_or_default();
                    let bid = r.book_id.clone();
                    if let Some(item) = self.epub_lib.iter_mut().find(|b| b.id == bid) {
                        item.bookmarks.retain(|bm| !(bm.chapter == ch && bm.page == pg));
                        item.bookmarks.insert(0, EpubBookmark {
                            chapter: ch,
                            page: pg,
                            label: format!("{ch_title} · p.{}", pg + 1),
                            snippet,
                        });
                        self.save_epub_lib();
                    }
                    if let Some(r) = self.epub_reader.as_mut() {
                        r.drawer = Drawer::Marks;
                    }
                }
            }
            OP_CLIP_NOTES => {
                if let Some(clip) = self.epub_reader.as_ref().map(|r| r.current_clip_payload()) {
                    self.clip_to_notes(clip);
                }
            }
            OP_OPEN_SEARCH => {
                let q = self.epub_reader.as_ref().map(|r| r.search_query.clone()).unwrap_or_default();
                self.open_name(ui::EPUB_SEARCH, &q);
            }
            OP_CLOSE_DRAWER => {
                if let Some(r) = self.epub_reader.as_mut() {
                    r.drawer = Drawer::None;
                }
            }
            OP_JUMP_CH => {
                if let Some(r) = self.epub_reader.as_mut() {
                    if idx < r.book.chapters.len() {
                        r.chapter = idx;
                        r.page = 0;
                        r.cache_key.0 = usize::MAX;
                        r.drawer = Drawer::None;
                    }
                }
                self.epub_save_progress();
            }
            OP_JUMP_MARK => {
                let target = self.epub_reader.as_ref().and_then(|r| {
                    self.epub_lib.iter().find(|b| b.id == r.book_id)?.bookmarks.get(idx).map(|bm| (bm.chapter, bm.page))
                });
                if let (Some((ch, pg)), Some(r)) = (target, self.epub_reader.as_mut()) {
                    r.chapter = ch.min(r.book.chapters.len().saturating_sub(1));
                    r.page = pg;
                    r.cache_key.0 = usize::MAX;
                    r.drawer = Drawer::None;
                }
                self.epub_save_progress();
            }
            OP_DEL_MARK => {
                let bid = self.epub_reader.as_ref().map(|r| r.book_id.clone());
                if let Some(bid) = bid {
                    if let Some(item) = self.epub_lib.iter_mut().find(|b| b.id == bid) {
                        if idx < item.bookmarks.len() {
                            item.bookmarks.remove(idx);
                            self.save_epub_lib();
                        }
                    }
                }
            }
            OP_SCRUB => {
                if let Some(r) = self.epub_reader.as_mut() {
                    let n = r.book.chapters.len();
                    if n > 0 {
                        r.chapter = idx.min(n - 1);
                        r.page = 0;
                        r.cache_key.0 = usize::MAX;
                    }
                }
                self.epub_save_progress();
            }
            _ => {}
        }
    }

    pub(super) fn paint_epub(&mut self, buf: &Surface) {
        if self.epub_reader.is_some() {
            self.paint_epub_reader(buf);
        } else {
            self.paint_epub_shelf(buf);
        }
    }

    fn paint_epub_shelf(&mut self, buf: &Surface) {
        let c = Canvas::new(buf);
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let area = self.content;
        c.fill(&area, k.page);

        let w = s(920).min(area.right - s(40));
        let x = (area.right - w) / 2;
        let n = self.epub_lib.len();
        let y0 = area.top + s(20) - self.scroll;

        let sub = if n == 0 {
            "Pure-Rust EPUB 2.0 & 3.0 reader  ·  Zero WebView2".to_string()
        } else if n == 1 {
            "1 book in library  ·  Pure-Rust native engine".to_string()
        } else {
            format!("{n} books in library  ·  Pure-Rust native engine")
        };

        let open_w = c.text_width("Open EPUB", &self.fonts.semi) + s(50);
        self.hero(&c, rect(x, y0, w, s(88)), "EPUB Reader", &sub, open_w);
        let right = x + w - s(20);
        self.pill(&c, rect(right - open_w, y0 + s(25), open_w, s(38)), "\u{E710}", "Open EPUB", Hit::Epub(OP_OPEN_EPUB, 0), true);

        let y1 = y0 + s(104);
        if n == 0 {
            self.scroll_max = 0;
            self.empty(&c, rect(x, y1, w, s(210)), "\u{E736}", "Your bookshelf is empty — click Open EPUB to add a book");
            return;
        }

        let gap = s(18);
        let cols = if w >= s(820) { 4 } else if w >= s(600) { 3 } else { 2 };
        let cw = (w - (cols - 1) * gap) / cols;
        let cover_h = (cw * 122) / 100;
        let card_h = cover_h + s(74);
        let rows = ((n as i32) + cols - 1) / cols;
        self.scroll_max = (s(124) + rows * (card_h + gap) - (area.bottom - area.top)).max(0);

        for i in 0..n {
            let col_i = i as i32 % cols;
            let row_i = i as i32 / cols;
            let r = rect(x + col_i * (cw + gap), y1 + row_i * (card_h + gap), cw, card_h);
            if r.top > area.bottom {
                break;
            }
            if r.bottom < area.top {
                continue;
            }

            let read_hit = Hit::Epub(OP_READ, i);
            let del_hit = Hit::Epub(OP_REMOVE, i);
            let g = self.glow(read_hit);
            self.card(&c, &r, g);
            self.hits.push((r, read_hit));

            let book = self.epub_lib[i].clone();
            let cr = rect(r.left + s(12), r.top + s(12), cw - s(24), cover_h - s(16));

            if let Some(cover_img) = self.epub_covers.get(&book.id) {
                c.image_round(cover_img, &cr, s(10));
                // Subtle frame around real cover
                c.ring(&cr, s(10), 1, 0x28000000, 0x28000000);
            } else {
                // Hardcover fallback design for EPUBs that contain no embedded cover image
                let (p0, p1) = COVER_PALETTES[book.palette % COVER_PALETTES.len()];
                c.round2(&cr, s(10), op(p0), op(p1));
                c.fill(&rect(cr.left + s(11), cr.top, s(2), cr.bottom - cr.top), 0x48000000);
                c.fill(&rect(cr.left + s(13), cr.top, s(1), cr.bottom - cr.top), 0x38ffffff);
                let inner_l = cr.left + s(24);
                let inner_r = cr.right - s(16);
                let rule_h = 1;
                c.fill(&rect(inner_l, cr.top + s(26), inner_r - inner_l, rule_h), 0x55ffffff);
                c.fill(&rect(inner_l, cr.bottom - s(46), inner_r - inner_l, rule_h), 0x55ffffff);
                let cov_title_font = Font::with_face("Georgia", s(18), 700, false);
                c.para_long(&book.title, &RECT {
                    left: inner_l,
                    top: cr.top + s(46),
                    right: inner_r,
                    bottom: cr.bottom - s(64),
                }, &cov_title_font, 0xffffffff);
                if !book.author.is_empty() && book.author != "Unknown Author" {
                    c.text(&book.author, &RECT {
                        left: inner_l,
                        top: cr.bottom - s(38),
                        right: inner_r,
                        bottom: cr.bottom - s(16),
                    }, &self.fonts.small, 0xddffffff, LEFT);
                } else {
                    c.text("EPUB", &RECT {
                        left: inner_l,
                        top: cr.bottom - s(38),
                        right: inner_r,
                        bottom: cr.bottom - s(16),
                    }, &self.fonts.small, 0xbbffffff, LEFT);
                }
            }

            // Progress pill bottom-right so it never collides with the spine crease or author name
            if book.progress_pct > 0 {
                let pl = format!("{}%", book.progress_pct);
                let pw = c.text_width(&pl, &self.fonts.small) + s(14);
                let pr = rect(cr.right - pw - s(8), cr.bottom - s(26), pw, s(19));
                c.round(&pr, s(6), 0xaa000000);
                c.text(&pl, &pr, &self.fonts.small, 0xffffffff, CENTER);
            }

            // Delete button top-right of cover
            let dr = rect(cr.right - s(28), cr.top + s(8), s(22), s(22));
            c.round(&dr, s(11), 0x88000000);
            c.text("\u{E711}", &dr, &self.fonts.tiny, 0xffffffff, CENTER);
            self.hits.push((dr, del_hit));

            let fy = cr.bottom + s(8);
            c.text(&book.title, &RECT { left: r.left + s(14), top: fy, right: r.right - s(14), bottom: fy + s(20) }, &self.fonts.bold, k.text, LEFT);
            let meta = if !book.author.is_empty() && book.author != "Unknown Author" {
                book.author.clone()
            } else {
                book.size_label()
            };
            c.text(&meta, &RECT { left: r.left + s(14), top: fy + s(20), right: r.right - s(14), bottom: fy + s(38) }, &self.fonts.small, k.dim, LEFT);

            // Thin progress bar at bottom of card
            let bar_r = rect(r.left + s(14), fy + s(44), cw - s(28), s(3));
            c.round(&bar_r, s(2), op(k.hover));
            if book.progress_pct > 0 {
                let fw = ((bar_r.right - bar_r.left) * book.progress_pct as i32) / 100;
                let (ga, gb) = self.grad();
                c.round2(&rect(bar_r.left, bar_r.top, fw.max(s(4)), s(3)), s(2), ga, gb);
            }
        }
    }

    fn paint_epub_reader(&mut self, buf: &Surface) {
        self.scroll_max = 0;
        let c = Canvas::new(buf);
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let area = self.content;
        let (ga, gb) = self.grad();
        let ac = self.ac();
        c.fill(&area, k.page);

        let top_h = s(46);
        let foot_h = s(38);
        let header_r = rect(area.left, area.top, area.right - area.left, top_h);
        let footer_r = rect(area.left, area.bottom - foot_h, area.right - area.left, foot_h);
        let body_r = rect(area.left, header_r.bottom, area.right - area.left, (footer_r.top - header_r.bottom).max(s(120)));

        // Top reader bar
        c.fill(&header_r, k.bar);
        c.fill(&rect(header_r.left, header_r.bottom - 1, header_r.right - header_r.left, 1), k.hover);

        let Some(r_state) = self.epub_reader.as_mut() else { return };
        let body_w = body_r.right - body_r.left;
        let use_spread = r_state.spread && body_w >= s(820);
        let outer_pad_x = if use_spread { s(44) } else { (body_w - s(760).min(body_w - s(64))).max(s(48)) / 2 };
        let pad_y = s(32);
        let col_gap = s(56);
        let col_w = if use_spread {
            ((body_w - outer_pad_x * 2 - col_gap) / 2).max(s(220))
        } else {
            (body_w - outer_pad_x * 2).max(s(240))
        };
        let col_h = (body_r.bottom - body_r.top - pad_y * 2).max(s(100));

        // Rebuild pagination cache if dimensions / chapter / typography changed
        let key = (r_state.chapter, col_w, col_h, r_state.font_idx, r_state.font_px, r_state.spacing, dpi);
        let rf = ReaderFonts::new(r_state.font_idx, s(r_state.font_px));
        if r_state.cache_key != key {
            let gap_scale = match r_state.spacing {
                0 => 0.72,
                2 => 1.38,
                _ => 1.0,
            };
            let blocks = r_state
                .book
                .chapters
                .get(r_state.chapter)
                .map(|ch| ch.blocks.as_slice())
                .unwrap_or(&[]);
            r_state.pages = paginate_chapter(&c, blocks, col_w, col_h, &rf, gap_scale, s);
            r_state.cache_key = key;
            if r_state.page >= r_state.pages.len() {
                let last = r_state.pages.len().saturating_sub(1);
                r_state.page = if use_spread { last & !1 } else { last };
            }
        }
        if use_spread && r_state.page % 2 == 1 {
            r_state.page = r_state.page.saturating_sub(1);
        }

        // Snapshot reader fields so we can call `self.pill` / `self.button` cleanly
        let book_id = r_state.book_id.clone();
        let book_title = r_state.book.meta.title.clone();
        let ch_idx = r_state.chapter;
        let ch_count = r_state.book.chapters.len().max(1);
        let ch_title = r_state.book.chapters.get(ch_idx).map(|ch| ch.title.clone()).unwrap_or_default();
        let pg_idx = r_state.page;
        let pg_count = r_state.pages.len().max(1);
        let spread_on = r_state.spread;
        let font_idx = r_state.font_idx;
        let font_px = r_state.font_px;
        let spacing = r_state.spacing;
        let drawer = r_state.drawer;

        // Paint top bar controls
        let by = header_r.top + s(8);
        let bh = s(30);
        let mut lx = header_r.left + s(12);
        let lib_w = c.text_width("Library", &self.fonts.semi) + s(44);
        self.pill(&c, rect(lx, by, lib_w, bh), "\u{E72B}", "Library", Hit::Epub(OP_BACK_LIB, 0), false);
        lx += lib_w + s(14);

        // Right toolbar controls
        let mut rx = header_r.right - s(12);
        let draw_chip = |this: &mut Self, rx: &mut i32, label: &str, glyph: &str, hit: Hit, active: bool| {
            if label.is_empty() {
                let w = s(30);
                let r = rect(*rx - w, by, w, bh);
                if active {
                    c.round(&r, s(8), op(k.hover));
                    c.text(glyph, &r, &this.fonts.icon, ac, CENTER);
                    this.hits.push((r, hit));
                } else {
                    this.button(&c, r, glyph, hit, true, Some(k.dim));
                }
                *rx -= w + s(4);
            } else {
                let w = c.text_width(label, &this.fonts.semi) + if glyph.is_empty() { s(22) } else { s(42) };
                let r = rect(*rx - w, by, w, bh);
                this.pill(&c, r, glyph, label, hit, active);
                *rx -= w + s(6);
            }
        };
        draw_chip(self, &mut rx, "TOC", "\u{E8FD}", Hit::Epub(OP_TOGGLE_TOC, 0), drawer == Drawer::Toc);
        draw_chip(self, &mut rx, "", "\u{E721}", Hit::Epub(OP_OPEN_SEARCH, 0), drawer == Drawer::Search);
        draw_chip(self, &mut rx, "", "\u{E734}", Hit::Epub(OP_TOGGLE_MARKS, 0), drawer == Drawer::Marks);
        draw_chip(self, &mut rx, "", "\u{E710}", Hit::Epub(OP_ADD_MARK, 0), false);
        draw_chip(self, &mut rx, "Note", "\u{E70B}", Hit::Epub(OP_CLIP_NOTES, 0), false);
        rx -= s(6);
        draw_chip(self, &mut rx, if use_spread { "Spread" } else { "Single" }, "", Hit::Epub(OP_SPREAD, 0), spread_on);
        draw_chip(self, &mut rx, FONT_FACES[font_idx].1, "", Hit::Epub(OP_FONT_FACE, 0), false);
        draw_chip(self, &mut rx, "A+", "", Hit::Epub(OP_FONT_UP, 0), false);
        let sz_lbl = format!("{font_px}");
        let sz_w = s(28);
        c.text(&sz_lbl, &rect(rx - sz_w, by, sz_w, bh), &self.fonts.small, k.dim, CENTER);
        rx -= sz_w + s(2);
        draw_chip(self, &mut rx, "A-", "", Hit::Epub(OP_FONT_DOWN, 0), false);
        let sp_lbl = match spacing { 0 => "Tight", 2 => "Airy", _ => "Norm" };
        draw_chip(self, &mut rx, sp_lbl, "", Hit::Epub(OP_SPACING, 0), false);

        // Title in remaining space
        if rx > lx + s(80) {
            c.text(&book_title, &RECT { left: lx, top: header_r.top, right: rx - s(10), bottom: header_r.bottom }, &self.fonts.bold, k.text, LEFT);
        }

        // Paint page surface(s)
        let card_pad = s(20);
        let page_x_l = body_r.left + outer_pad_x;
        let page_y = body_r.top + pad_y;
        let sheet_l = rect(page_x_l - card_pad, body_r.top + s(12), col_w + card_pad * 2, (body_r.bottom - body_r.top) - s(24));

        if use_spread {
            let whole = rect(sheet_l.left, sheet_l.top, col_w * 2 + col_gap + card_pad * 2, sheet_l.bottom - sheet_l.top);
            c.round(&whole, s(12), op(k.hover));
            c.round(&inset(&whole, 1), s(11), op(k.field));
            // Subtle center book spine crease shadow
            let mid_x = body_r.left + body_w / 2;
            c.fill(&rect(mid_x - s(12), whole.top + s(6), s(12), whole.bottom - whole.top - s(12)), k.bar);
            c.shade(&rect(mid_x - s(18), whole.top + s(6), s(18), whole.bottom - whole.top - s(12)), 0x10000000);
            c.shade(&rect(mid_x, whole.top + s(6), s(14), whole.bottom - whole.top - s(12)), 0x0b000000);
            c.fill(&rect(mid_x, whole.top + s(6), 1, whole.bottom - whole.top - s(12)), k.hover);
        } else {
            c.round(&sheet_l, s(12), op(k.hover));
            c.round(&inset(&sheet_l, 1), s(11), op(k.field));
        }

        // Click zones (left half = prev, right half = next)
        let mid_click = body_r.left + body_w / 2;
        if drawer == Drawer::None {
            self.hits.push((RECT { left: body_r.left, top: body_r.top, right: mid_click, bottom: body_r.bottom }, Hit::Epub(OP_PREV, 0)));
            self.hits.push((RECT { left: mid_click, top: body_r.top, right: body_r.right, bottom: body_r.bottom }, Hit::Epub(OP_NEXT, 0)));
        }

        // Render blocks for left page (and right page in spread mode)
        let paint_page = |px: i32, page_opt: Option<&PageLayout>| {
            let Some(pg) = page_opt else { return };
            for pb in &pg.blocks {
                let top = page_y + pb.y;
                match &pb.kind {
                    Block::Heading(1, txt) => c.para_long(txt, &rect(px, top, col_w, pb.h + s(4)), &rf.h1, k.text),
                    Block::Heading(2, txt) => c.para_long(txt, &rect(px, top, col_w, pb.h + s(4)), &rf.h2, k.text),
                    Block::Heading(_, txt) => c.para_long(txt, &rect(px, top, col_w, pb.h + s(4)), &rf.h3, ac),
                    Block::Para(txt) => c.para_long(txt, &rect(px, top, col_w, pb.h + s(4)), &rf.body, k.text),
                    Block::Quote(txt) => {
                        c.round(&rect(px + s(4), top + s(2), s(3), (pb.h - s(4)).max(s(8))), s(2), op(ac));
                        c.para_long(txt, &rect(px + s(18), top, col_w - s(24), pb.h + s(4)), &rf.quote, k.dim);
                    }
                    Block::ListItem(bullet, txt) => {
                        c.text(bullet, &rect(px, top, s(16), s(24)), &rf.body, ac, CENTER);
                        c.para_long(txt, &rect(px + s(20), top, col_w - s(22), pb.h + s(4)), &rf.body, k.text);
                    }
                    Block::Rule => {
                        let rw = (col_w / 3).max(s(80));
                        c.fill(&rect(px + (col_w - rw) / 2, top, rw, 1), k.hover);
                    }
                }
            }
        };

        if let Some(r_state) = self.epub_reader.as_ref() {
            paint_page(page_x_l, r_state.pages.get(pg_idx));
            if use_spread {
                let page_x_r = page_x_l + col_w + col_gap;
                paint_page(page_x_r, r_state.pages.get(pg_idx + 1));
            }
        }

        // Subtle Prev / Next arrows on edges
        let ay = body_r.top + (body_r.bottom - body_r.top) / 2 - s(20);
        self.button(&c, rect(body_r.left + s(6), ay, s(28), s(40)), "\u{E76B}", Hit::Epub(OP_PREV, 0), ch_idx > 0 || pg_idx > 0, Some(k.dim));
        let has_next = pg_idx + (if use_spread { 2 } else { 1 }) < pg_count || ch_idx + 1 < ch_count;
        self.button(&c, rect(body_r.right - s(34), ay, s(28), s(40)), "\u{E76C}", Hit::Epub(OP_NEXT, 0), has_next, Some(k.dim));

        // Bottom footer bar + progress bar
        c.fill(&footer_r, k.bar);
        let pct_f = ((ch_idx as f64 + (pg_idx as f64 + 1.0) / pg_count as f64) / ch_count as f64).clamp(0.0, 1.0);
        let pct = (pct_f * 100.0).round() as u8;
        c.fill(&rect(footer_r.left, footer_r.top, footer_r.right - footer_r.left, s(2)), k.hover);
        let prog_w = ((footer_r.right - footer_r.left) as f64 * pct_f) as i32;
        c.round2(&rect(footer_r.left, footer_r.top, prog_w.max(s(2)), s(2)), 0, ga, gb);

        let page_lbl = if use_spread && pg_idx + 1 < pg_count {
            format!("Ch. {}/{ch_count}  ·  pp. {}-{}/{pg_count}  ·  {pct}%", ch_idx + 1, pg_idx + 1, pg_idx + 2)
        } else {
            format!("Ch. {}/{ch_count}  ·  p. {}/{pg_count}  ·  {pct}%", ch_idx + 1, pg_idx + 1)
        };
        let pw = c.text_width(&page_lbl, &self.fonts.small) + s(16);
        c.text(&ch_title, &RECT { left: footer_r.left + s(18), top: footer_r.top, right: footer_r.right - pw - s(24), bottom: footer_r.bottom }, &self.fonts.small, k.dim, LEFT);
        c.text(&page_lbl, &RECT { left: footer_r.right - pw - s(16), top: footer_r.top, right: footer_r.right - s(16), bottom: footer_r.bottom }, &self.fonts.small, k.dim, RIGHT);

        // Optional right-side overlay drawer (TOC / Bookmarks / Search)
        if drawer != Drawer::None {
            let dw = s(320).min(body_w - s(40));
            let dr = rect(body_r.right - dw, body_r.top, dw, body_r.bottom - body_r.top);
            c.shade(&rect(body_r.left, body_r.top, body_w - dw, body_r.bottom - body_r.top), 0x33000000);
            self.hits.push((rect(body_r.left, body_r.top, body_w - dw, body_r.bottom - body_r.top), Hit::Epub(OP_CLOSE_DRAWER, 0)));
            c.fill(&dr, k.field);
            c.fill(&rect(dr.left, dr.top, 1, dr.bottom - dr.top), k.hover);

            let dhead = rect(dr.left, dr.top, dw, s(44));
            c.fill(&dhead, k.bar);
            c.fill(&rect(dhead.left, dhead.bottom - 1, dw, 1), k.hover);
            let title = match drawer {
                Drawer::Toc => "Table of Contents",
                Drawer::Marks => "Bookmarks",
                Drawer::Search => "Search Results",
                Drawer::None => "",
            };
            c.text(title, &rect(dhead.left + s(16), dhead.top, dw - s(54), s(44)), &self.fonts.bold, k.text, LEFT);
            self.button(&c, rect(dhead.right - s(38), dhead.top + s(7), s(30), s(30)), "\u{E711}", Hit::Epub(OP_CLOSE_DRAWER, 0), true, Some(k.dim));

            let list_top = dhead.bottom + s(8);
            let d_scroll = self.epub_reader.as_ref().map_or(0, |r| r.drawer_scroll);
            let mut iy = list_top;
            let foot_ctrl_h = s(36);
            let list_bottom = dr.bottom - foot_ctrl_h;
            let mut total_items = 0usize;
            let mut visible_cap = 1usize;
            match drawer {
                Drawer::Toc => {
                    let toc_items = self.epub_reader.as_ref().map(|r| r.book.toc.clone()).unwrap_or_default();
                    total_items = toc_items.len();
                    visible_cap = ((list_bottom - list_top) / s(32)).max(1) as usize;
                    let start = d_scroll.min(total_items.saturating_sub(visible_cap));
                    for t in toc_items.into_iter().skip(start) {
                        if iy + s(32) > list_bottom { break; }
                        let rr = rect(dr.left + s(8), iy, dw - s(16), s(30));
                        let hit = Hit::Epub(OP_JUMP_CH, t.chapter_idx);
                        let active = t.chapter_idx == ch_idx;
                        let g = self.glow(hit);
                        if active {
                            c.round(&rr, s(8), op(k.hover));
                        } else if g > 0.0 {
                            c.round(&rr, s(8), ((g * 140.0) as u32) << 24 | k.hover);
                        }
                        c.text(&t.title, &rect(rr.left + s(12), rr.top, rr.right - rr.left - s(20), s(30)), &self.fonts.ui, if active { ac } else { k.text }, LEFT);
                        self.hits.push((rr, hit));
                        iy += s(32);
                    }
                }
                Drawer::Marks => {
                    let marks = self.epub_lib.iter().find(|b| b.id == book_id).map(|b| b.bookmarks.clone()).unwrap_or_default();
                    total_items = marks.len();
                    visible_cap = ((list_bottom - list_top) / s(58)).max(1) as usize;
                    let start = d_scroll.min(total_items.saturating_sub(visible_cap));
                    if marks.is_empty() {
                        c.para("No bookmarks yet. Click + in the toolbar to bookmark the current page.", &rect(dr.left + s(18), iy + s(16), dw - s(36), s(80)), &self.fonts.small, k.dim);
                    }
                    for (mi, bm) in marks.iter().enumerate().skip(start) {
                        if iy + s(58) > list_bottom { break; }
                        let rr = rect(dr.left + s(8), iy, dw - s(16), s(52));
                        let jhit = Hit::Epub(OP_JUMP_MARK, mi);
                        let dhit = Hit::Epub(OP_DEL_MARK, mi);
                        c.round(&rr, s(8), op(k.bar));
                        self.hits.push((rr, jhit));
                        c.text(&bm.label, &rect(rr.left + s(10), rr.top + s(4), dw - s(64), s(20)), &self.fonts.semi, k.text, LEFT);
                        c.text(&bm.snippet, &rect(rr.left + s(10), rr.top + s(24), dw - s(64), s(22)), &self.fonts.small, k.dim, LEFT);
                        self.button(&c, rect(rr.right - s(30), rr.top + s(11), s(26), s(28)), "\u{E711}", dhit, true, Some(k.dim));
                        iy += s(58);
                    }
                }
                Drawer::Search => {
                    let (q, hits) = self
                        .epub_reader
                        .as_ref()
                        .map(|r| (r.search_query.clone(), r.search_hits.clone()))
                        .unwrap_or_default();
                    total_items = hits.len();
                    visible_cap = ((list_bottom - list_top) / s(64)).max(1) as usize;
                    let start = d_scroll.min(total_items.saturating_sub(visible_cap));
                    if hits.is_empty() {
                        let msg = if q.is_empty() { "Click Search to find text across all chapters." } else { "No matches found." };
                        c.para(msg, &rect(dr.left + s(18), iy + s(16), dw - s(36), s(60)), &self.fonts.small, k.dim);
                    }
                    for sh in hits.into_iter().skip(start) {
                        if iy + s(64) > list_bottom { break; }
                        let rr = rect(dr.left + s(8), iy, dw - s(16), s(58));
                        let hit = Hit::Epub(OP_JUMP_CH, sh.chapter_idx);
                        c.round(&rr, s(8), op(k.bar));
                        self.hits.push((rr, hit));
                        c.text(&sh.chapter_title, &rect(rr.left + s(10), rr.top + s(5), dw - s(32), s(18)), &self.fonts.semi, ac, LEFT);
                        c.para(&sh.snippet, &rect(rr.left + s(10), rr.top + s(24), dw - s(32), s(30)), &self.fonts.small, k.dim);
                        iy += s(64);
                    }
                }
                Drawer::None => {}
            }

            // Drawer scroll footer when items exceed visible height
            if total_items > visible_cap {
                let dfoot = rect(dr.left, list_bottom, dw, foot_ctrl_h);
                c.fill(&dfoot, k.bar);
                c.fill(&rect(dfoot.left, dfoot.top, dw, 1), k.hover);
                let start = d_scroll.min(total_items.saturating_sub(visible_cap));
                let end_i = (start + visible_cap).min(total_items);
                let lbl = format!("{}–{} of {total_items}", start + 1, end_i);
                c.text(&lbl, &rect(dfoot.left + s(14), dfoot.top, dw - s(92), foot_ctrl_h), &self.fonts.small, k.dim, LEFT);
                self.button(&c, rect(dfoot.right - s(68), dfoot.top + s(4), s(28), s(28)), "\u{E70E}", Hit::Epub(OP_DRAWER_UP, 0), start > 0, Some(k.dim));
                self.button(&c, rect(dfoot.right - s(36), dfoot.top + s(4), s(28), s(28)), "\u{E70D}", Hit::Epub(OP_DRAWER_DOWN, 0), end_i < total_items, Some(k.dim));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_epub_titles_and_sizes() {
        assert_eq!(EpubItem::pretty_title("dune_frank_herbert.2024"), "dune frank herbert 2024");
        let b = EpubItem {
            id: "abc".into(),
            title: "Test".into(),
            author: "".into(),
            rel_path: "abc.epub".into(),
            cover_rel: None,
            file_size: 2_500_000,
            added_at: 0,
            palette: 0,
            chapter: 0,
            page: 0,
            progress_pct: 0,
            bookmarks: vec![],
        };
        assert_eq!(b.size_label(), "2.4 MB");
    }
}
