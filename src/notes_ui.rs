//! Hybrid Browso Notes workspace (`browso://notes`).
//! The library shelf renders natively on Rust `Canvas` (~1 MB RAM idle, zero WebView2 startup overhead).
//! Opening a notebook hands off to the trimmed, 5-theme-locked offidia editor (`https://notes.browso.local`),
//! bundled compressed in `assets/notes.zip` and inflated via our pure-Rust `zip_rs` inflater.
//! Based on offidia (`cr545l/offidia`, Twemoji CC-BY 4.0).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use super::*;
use super::ui::{inset, lerp, op};

pub const OP_NEW: u8 = 0;
pub const OP_IMPORT: u8 = 1;
pub const OP_OPEN: u8 = 2;
pub const OP_EXPORT: u8 = 3;
pub const OP_REMOVE: u8 = 4;

const NOTES_APP_VERSION: &str = "browso-notes-v7-welcome-brand";
const DOC_SCRIPT_MARKER: &str = r#"<script type="application/offidia+json" id="offidia-doc">"#;
const MAX_NOTEBOOKS: usize = 200;
const NOTES_ZIP: &[u8] = include_bytes!("../assets/notes.zip");

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct NoteBook {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub pages: usize,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub size_bytes: u64,
}

pub fn clean_id(raw: &str) -> String {
    let s: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(48)
        .collect();
    if s.is_empty() {
        format!("nb-{}", now())
    } else {
        s
    }
}

pub fn starter_doc_json(doc_id: &str, title: &str) -> String {
    let ts = "2026-12-31T00:00:00.000Z";
    let doc = serde_json::json!({
        "format": "offidia/notes",
        "version": 1,
        "docId": doc_id,
        "title": title,
        "icon": "📒",
        "home": "p-start",
        "modified": ts,
        "pages": [{
            "id": "p-start",
            "title": "Welcome to Browso Notes",
            "icon": "👋",
            "parent": serde_json::Value::Null,
            "created": ts,
            "updated": ts,
            "blocks": [
                { "id": "b-w1", "type": "p", "html": "<b>Browso Notes</b> is your local-first workspace for notes, docs, checklists, databases, diagrams, and equations — built right into Browso with zero cloud account required." },
                { "id": "b-w2", "type": "callout", "icon": "✨", "color": "blue_bg", "html": "<b>Auto-saved locally.</b> Every edit is written straight to Browso storage with no file-picker prompts. Press <code>Ctrl+S</code> anytime to flush immediately, and switch Browso themes to recolor Notes live." },
                { "id": "b-w3", "type": "h2", "html": "Quick Start: Editing & Shortcuts" },
                { "id": "b-w4", "type": "bullet", "html": "Type <code>/</code> on any line to open the block menu (headings, lists, toggles, callouts, tables, databases, equations, Mermaid, and more)." },
                { "id": "b-w5", "type": "bullet", "html": "Start a line with Markdown shortcuts: <code>#</code> heading · <code>-</code> bullet · <code>1.</code> numbered list · <code>[]</code> to-do · <code>&gt;</code> quote · <code>&gt;&gt;</code> toggle · <code>```</code> code · <code>---</code> divider." },
                { "id": "b-w6", "type": "bullet", "html": "Format text inline with <code>**bold**</code>, <code>*italic*</code>, <code>~~strike~~</code>, <code>`code`</code>, <code>$$equation$$</code>, or select text (<code>Ctrl+B</code> · <code>Ctrl+I</code> · <code>Ctrl+U</code> · <code>Ctrl+E</code> · <code>Ctrl+K</code>)." },
                { "id": "b-w7", "type": "bullet", "html": "Use <code>[[</code> or <code>@</code> to link pages and blocks, <code>Tab</code> / <code>Shift+Tab</code> to indent, drag <code>⋮⋮</code> handles to reorder or create columns, and press <code>Ctrl+P</code> to jump to any page." },
                { "id": "b-w8", "type": "h2", "html": "Page Templates" },
                { "id": "b-w9", "type": "bullet", "html": "Open the bottom-left workspace menu → <b>Page templates…</b> to create pages from built-in templates: <b>Meeting notes · To-do list · Journal · Project plan · Reading list · Weekly plan</b>." },
                { "id": "b-w10", "type": "bullet", "html": "Click <b>⋯ → Save as page template</b> on any page to save it (with subpages) under <b>My templates</b>. Rename, edit, or delete saved templates in the templates window." },
                { "id": "b-w11", "type": "bullet", "html": "Type <code>/templates</code> anywhere in a page to insert a template's content right where your cursor is." },
                { "id": "b-w12", "type": "callout", "icon": "🗓️", "html": "<b>Example included:</b> Open <b>Page templates…</b> and check <b>My templates</b> — <b>Weekly meeting notes</b> is already ready to use or customize." },
                { "id": "b-w13", "type": "h2", "html": "Databases, Diagrams & Import/Export" },
                { "id": "b-w14", "type": "bullet", "html": "Create databases with <code>/database</code> — switch between Table, Board, List, Gallery, Calendar, Timeline, Chart, Form, and Feed views with formulas, relations, and rollups." },
                { "id": "b-w15", "type": "bullet", "html": "Use <code>```mermaid</code> code blocks for flowcharts and sequence diagrams, and <code>/equation</code> for LaTeX math." },
                { "id": "b-w16", "type": "bullet", "html": "From the <code>browso://notes</code> shelf, <b>Import .html</b> loads any compatible single-file HTML/JSON notebook, and <b>Export .html</b> saves a portable standalone copy." },
                { "id": "b-w17", "type": "h2", "html": "Try It Now" },
                { "id": "b-w18", "type": "todo", "html": "Type / below to insert a block or /templates", "checked": false },
                { "id": "b-w19", "type": "todo", "html": "Open Page templates… and try Weekly meeting notes", "checked": false },
                { "id": "b-w20", "type": "todo", "html": "Create a subpage from the sidebar + button", "checked": false }
            ]
        }],
        "templates": [{
            "id": "tpl-weekly-meeting",
            "name": "Weekly meeting notes",
            "icon": "🗓️",
            "created": ts,
            "root": "p-tpl-weekly",
            "pages": [{
                "id": "p-tpl-weekly",
                "title": "Weekly meeting — ",
                "icon": "🗓️",
                "parent": serde_json::Value::Null,
                "created": ts,
                "blocks": [
                    { "id": "b-tw-1", "type": "p", "html": "<b>Date</b>: · <b>Attendees</b>:" },
                    { "id": "b-tw-2", "type": "h2", "html": "Last week" },
                    { "id": "b-tw-3", "type": "bullet", "html": "" },
                    { "id": "b-tw-4", "type": "h2", "html": "This week" },
                    { "id": "b-tw-5", "type": "todo", "html": "" },
                    { "id": "b-tw-6", "type": "h2", "html": "Blockers" },
                    { "id": "b-tw-7", "type": "callout", "html": "Note anything that needs help or review.", "icon": "🙋" }
                ]
            }]
        }],
        "assets": {}
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

/// Extracts `<script type="application/offidia+json" id="offidia-doc">...</script>` from an offidia HTML file.
pub fn extract_offidia_doc_json(html: &str) -> Option<String> {
    let start_tag = html.find(DOC_SCRIPT_MARKER).or_else(|| {
        let id_pos = html.find(r#"id="offidia-doc""#)?;
        html[..id_pos].rfind("<script")
    })?;
    let body_start = html[start_tag..].find('>')? + start_tag + 1;
    let body_end = html[body_start..].find("</script>")? + body_start;
    let raw = html[body_start..body_end].trim();
    if raw.is_empty() {
        return None;
    }
    Some(raw.to_string())
}

/// Splices a plain `offidia/notes` JSON string into an `offidia.html` shell safely (`<` escaped as `\u003c`).
pub fn splice_offidia_doc_json(shell_html: &str, doc_json: &str) -> Option<String> {
    let start_tag = shell_html.find(DOC_SCRIPT_MARKER)?;
    let body_start = shell_html[start_tag..].find('>')? + start_tag + 1;
    let body_end = shell_html[body_start..].find("</script>")? + body_start;
    let safe_json = doc_json.replace('<', "\\u003c");
    let mut out = String::with_capacity(shell_html.len() + safe_json.len());
    out.push_str(&shell_html[..body_start]);
    out.push('\n');
    out.push_str(&safe_json);
    out.push('\n');
    out.push_str(&shell_html[body_end..]);
    Some(out)
}

fn doc_meta(json_str: &str, fallback_title: &str) -> (String, usize) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return (fallback_title.to_string(), 1);
    };
    let title = v["title"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_title)
        .to_string();
    let pages = v["pages"].as_array().map_or(1, |a| a.len());
    (title, pages)
}

fn format_bytes(b: u64) -> String {
    if b >= 1_048_576 {
        format!("{:.1} MB", b as f64 / 1_048_576.0)
    } else if b >= 1024 {
        format!("{:.0} KB", (b as f64 / 1024.0).max(1.0))
    } else {
        format!("{b} B")
    }
}

impl App {
    pub(super) fn load_notes_lib(&mut self) {
        self.notes_lib = load::<Vec<NoteBook>>(&self.dir, "notes_library.json").unwrap_or_default();
    }

    pub(super) fn save_notes_lib(&self) {
        if !self.private {
            store::save_async(&self.dir, "notes_library.json", &self.notes_lib);
        }
    }

    fn notes_data_dir(&self) -> PathBuf {
        self.dir.join("notes")
    }

    fn notebook_path(&self, id: &str) -> PathBuf {
        self.notes_data_dir().join(format!("{}.json", clean_id(id)))
    }

    pub(super) fn ensure_notes_app(&self) -> PathBuf {
        let out_dir = self.dir.join("apps").join("notes");
        let marker = out_dir.join(".version");
        let ready = std::fs::read_to_string(&marker).ok().as_deref() == Some(NOTES_APP_VERSION)
            && out_dir.join("notes.html").exists()
            && out_dir.join("browso-notes.js").exists();
        if ready {
            return out_dir;
        }
        let _ = std::fs::create_dir_all(&out_dir);
        if let Ok(archive) = crate::zip_rs::ZipArchive::open(NOTES_ZIP.to_vec()) {
            for name in ["notes.html", "browso-notes.js"] {
                if let Ok(bytes) = archive.read(name) {
                    Self::write_asset_if_changed(&out_dir.join(name), &bytes);
                }
            }
            let _ = std::fs::write(&marker, NOTES_APP_VERSION);
        }
        out_dir
    }

    pub(super) fn create_notebook(&mut self, title: &str) {
        let clean_title = title.trim();
        let final_title = if clean_title.is_empty() { "Untitled Notebook" } else { clean_title };
        let id = format!("nb-{}-{}", now(), self.notes_lib.len() + 1);
        let json = starter_doc_json(&id, final_title);
        let _ = std::fs::create_dir_all(self.notes_data_dir());
        let path = self.notebook_path(&id);
        let tmp = path.with_extension("json.tmp");
        let size_bytes = json.len() as u64;
        if std::fs::write(&tmp, json.as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
        let nb = NoteBook {
            id: id.clone(),
            title: final_title.to_string(),
            pages: 1,
            updated_at: now(),
            size_bytes,
        };
        self.notes_lib.insert(0, nb);
        self.notes_lib.truncate(MAX_NOTEBOOKS);
        self.save_notes_lib();
        self.open_notebook(&id);
    }

    pub(super) fn import_notes_file(&mut self, path: &Path) {
        let Ok(raw) = std::fs::read_to_string(path) else {
            self.modals.push(Modal::Msg(format!("Could not read file:\n{}", path.display())));
            return;
        };
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let json_str = if ext == "html" || ext == "htm" {
            match extract_offidia_doc_json(&raw) {
                Some(j) => j,
                None => {
                    self.modals.push(Modal::Msg("This HTML file does not contain a Browso Notes document block.".into()));
                    return;
                }
            }
        } else {
            raw
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&json_str) else {
            self.modals.push(Modal::Msg("Notebook JSON is invalid or encrypted.".into()));
            return;
        };
        if val["format"].as_str() == Some("offidia/encrypted") {
            self.modals.push(Modal::Msg("Encrypted notebooks cannot be imported directly. Unlock it first, then export/import.".into()));
            return;
        }
        let fallback = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported Notebook");
        let (title, pages) = doc_meta(&json_str, fallback);
        let id = format!("nb-{}-{}", now(), self.notes_lib.len() + 1);
        let _ = std::fs::create_dir_all(self.notes_data_dir());
        let dst = self.notebook_path(&id);
        let tmp = dst.with_extension("json.tmp");
        let size_bytes = json_str.len() as u64;
        if std::fs::write(&tmp, json_str.as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &dst);
        }
        self.notes_lib.insert(0, NoteBook { id: id.clone(), title, pages, updated_at: now(), size_bytes });
        self.notes_lib.truncate(MAX_NOTEBOOKS);
        self.save_notes_lib();
        self.open_notebook(&id);
    }

    pub(super) fn open_notebook(&mut self, id: &str) {
        let cid = clean_id(id);
        let title = self
            .notes_lib
            .iter()
            .find(|n| n.id == cid)
            .map(|n| n.title.clone())
            .unwrap_or_else(|| "Browso Notes".into());
        let _ = self.ensure_notes_app();
        let theme = self.theme_key();
        let ac = format!("{:06x}", self.deep() & 0xffffff);
        let ach = format!("{:06x}", self.ac() & 0xffffff);
        let enc_id = player_ui::encode_segment(&cid);
        let enc_title = player_ui::encode_segment(&title);
        let url = format!(
            "https://notes.browso.local/notes.html?theme={theme}&accent={ac}&accentHover={ach}&nb={enc_id}&title={enc_title}"
        );
        let burn = self.cur().burn;
        self.open_with(&url, burn);
    }

    pub(super) fn clip_to_notes(&mut self, clip: notes_clip::ClipPayload) {
        if self.private {
            self.modals.push(Modal::Msg("Saving clips to Browso Notes is disabled in Private mode.".into()));
            return;
        }
        if clip.text.trim().is_empty() {
            self.modals.push(Modal::Msg("Select some text first to save it to Browso Notes.".into()));
            return;
        }
        let _ = std::fs::create_dir_all(self.notes_data_dir());
        let target_idx = if self.notes_lib.is_empty() {
            let id = format!("nb-{}-1", now());
            let title = "Web & EPUB Clips".to_string();
            let json = starter_doc_json(&id, &title);
            let path = self.notebook_path(&id);
            let tmp = path.with_extension("json.tmp");
            let size_bytes = json.len() as u64;
            if std::fs::write(&tmp, json.as_bytes()).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
            self.notes_lib.insert(0, NoteBook { id, title, pages: 1, updated_at: now(), size_bytes });
            0
        } else {
            0
        };
        let nb_id = self.notes_lib[target_idx].id.clone();
        let nb_title = self.notes_lib[target_idx].title.clone();
        let path = self.notebook_path(&nb_id);
        let Ok(doc_json) = std::fs::read_to_string(&path) else {
            self.modals.push(Modal::Msg("Could not read target Browso Notes notebook.".into()));
            return;
        };
        let st = unsafe {
            let mut s = windows::Win32::System::SystemInformation::GetSystemTime();
            if s.wYear == 0 { s.wYear = 2027; s.wMonth = 1; s.wDay = 1; }
            s
        };
        let now_iso = format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
        );
        let updated = match notes_clip::append_clip_to_doc_json(&doc_json, &clip, &now_iso) {
            Ok(j) => j,
            Err(e) => {
                self.modals.push(Modal::Msg(format!("Could not save clip to Notes:\n{e}")));
                return;
            }
        };
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, updated.as_bytes()).is_err() || std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
            self.modals.push(Modal::Msg("Failed to write updated notebook file.".into()));
            return;
        }
        let (title, pages) = doc_meta(&updated, &nb_title);
        if let Some(nb) = self.notes_lib.get_mut(target_idx) {
            nb.title = title;
            nb.pages = pages;
            nb.updated_at = now();
            nb.size_bytes = updated.len() as u64;
        }
        self.save_notes_lib();
        self.tell("Saved to Browso Notes".into(), nb_title, None);
    }

    pub(super) fn export_notebook_html(&mut self, idx: usize) {
        let Some(nb) = self.notes_lib.get(idx).cloned() else { return };
        let app_dir = self.ensure_notes_app();
        let Ok(shell) = std::fs::read_to_string(app_dir.join("notes.html")) else {
            self.modals.push(Modal::Msg("Notes shell template is missing.".into()));
            return;
        };
        let Ok(doc_json) = std::fs::read_to_string(self.notebook_path(&nb.id)) else {
            self.modals.push(Modal::Msg("Notebook data file not found.".into()));
            return;
        };
        let Some(html) = splice_offidia_doc_json(&shell, &doc_json) else {
            self.modals.push(Modal::Msg("Failed to build standalone HTML export.".into()));
            return;
        };
        let safe_name = crate::media::sanitize_filename(&format!("{}.html", nb.title));
        if let Some(dest) = crate::save_notes_html_file(self.hwnd, &safe_name) {
            if let Err(e) = std::fs::write(&dest, html.as_bytes()) {
                self.modals.push(Modal::Msg(format!("Export failed:\n{e}")));
            } else {
                self.tell("Notebook exported".into(), dest.file_name().unwrap_or_default().to_string_lossy().into_owned(), Some(dest));
            }
        }
    }

    /// Handles `chrome.webview.postMessage({ __browso_notes: ... })` from `https://notes.browso.local`.
    pub(super) fn handle_notes_msg(&mut self, tab_id: u64, raw_msg: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(raw_msg) else { return };
        let action = v["__browso_notes"].as_str().unwrap_or("");
        let id = clean_id(v["id"].as_str().unwrap_or(""));
        if id.is_empty() {
            return;
        }
        match action {
            "ready" => {
                let title = self
                    .notes_lib
                    .iter()
                    .find(|n| n.id == id)
                    .map(|n| n.title.clone())
                    .unwrap_or_else(|| "Browso Notes".into());
                let json = std::fs::read_to_string(self.notebook_path(&id))
                    .unwrap_or_else(|_| starter_doc_json(&id, &title));
                let Ok(id_js) = serde_json::to_string(&id) else { return };
                let Ok(title_js) = serde_json::to_string(&title) else { return };
                let Ok(json_js) = serde_json::to_string(&json) else { return };
                let js = format!(
                    "{} window.__browsoNotesLoad && window.__browsoNotesLoad({id_js}, {title_js}, {json_js});",
                    self.app_theme_js()
                );
                if let Some(i) = self.index(tab_id) {
                    if let Some(view) = self.tabs[i].view.as_ref() {
                        view.exec_js(&js);
                    }
                }
            }
            "save" => {
                if self.private {
                    return;
                }
                let Some(doc_json) = v["doc"].as_str() else { return };
                if doc_json.len() > 64 * 1024 * 1024 {
                    return;
                }
                let _ = std::fs::create_dir_all(self.notes_data_dir());
                let path = self.notebook_path(&id);
                let tmp = path.with_extension("json.tmp");
                let size_bytes = doc_json.len() as u64;
                if std::fs::write(&tmp, doc_json.as_bytes()).is_ok() {
                    let _ = std::fs::rename(&tmp, &path);
                }
                let (title, pages) = doc_meta(doc_json, v["title"].as_str().unwrap_or("Notebook"));
                if let Some(nb) = self.notes_lib.iter_mut().find(|n| n.id == id) {
                    nb.title = title;
                    nb.pages = pages;
                    nb.updated_at = now();
                    nb.size_bytes = size_bytes;
                } else {
                    self.notes_lib.insert(0, NoteBook { id, title, pages, updated_at: now(), size_bytes });
                    self.notes_lib.truncate(MAX_NOTEBOOKS);
                }
                self.save_notes_lib();
            }
            _ => {}
        }
    }

    pub(super) fn notes_act(&mut self, op: u8, idx: usize) {
        match op {
            OP_NEW => {
                self.open_name(ui::NOTE_NEW, "");
            }
            OP_IMPORT => {
                if let Some(p) = crate::pick_notes_file(self.hwnd) {
                    self.import_notes_file(&p);
                }
            }
            OP_OPEN => {
                if let Some(nb) = self.notes_lib.get(idx).cloned() {
                    self.open_notebook(&nb.id);
                }
            }
            OP_EXPORT => {
                self.export_notebook_html(idx);
            }
            OP_REMOVE if idx < self.notes_lib.len() => {
                let nb = self.notes_lib.remove(idx);
                let _ = std::fs::remove_file(self.notebook_path(&nb.id));
                self.save_notes_lib();
            }
            _ => {}
        }
    }

    pub(super) fn paint_notes(&mut self, buf: &Surface) {
        let c = Canvas::new(buf);
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let area = self.content;
        c.fill(&area, k.page);

        let w = s(860).min(area.right - s(40));
        let x = (area.right - w) / 2;
        let rh = s(78);
        let n = self.notes_lib.len();
        let fmt_h = s(40);
        self.scroll_max = (s(164) + fmt_h + n as i32 * rh - (area.bottom - area.top)).max(0);
        let y0 = area.top + s(20) - self.scroll;

        let sub = if n == 0 {
            "Local-first notebooks · blocks, databases, formulas, Mermaid & LaTeX".to_string()
        } else {
            format!("{n} notebook{}", if n == 1 { "" } else { "s" })
        };
        let new_w = s(142);
        let imp_w = s(126);
        let right = x + w - s(22);
        self.hero(&c, rect(x, y0, w, s(88)), "Notes", &sub, new_w + imp_w + s(18));
        self.pill(&c, rect(right - new_w, y0 + s(25), new_w, s(38)), "\u{E710}", "New Notebook", Hit::Notes(OP_NEW, 0), true);
        self.pill(&c, rect(right - new_w - s(8) - imp_w, y0 + s(25), imp_w, s(38)), "\u{E8E5}", "Import .html", Hit::Notes(OP_IMPORT, 0), false);

        // Capability strip
        let fy = y0 + s(102);
        c.round(&rect(x, fy, w, s(30)), s(10), op(k.field));
        c.text(
            "BLOCKS  ·  TABLES  ·  DATABASES (9 VIEWS)  ·  FORMULAS  ·  MERMAID  ·  LATEX  ·  AUTO-SAVE",
            &rect(x + s(14), fy, w - s(28), s(30)),
            &self.fonts.tiny,
            k.dim,
            CENTER,
        );

        let ly = fy + fmt_h;
        if n == 0 {
            let eh = s(220);
            let er = rect(x, ly + s(8), w, eh);
            c.round(&er, s(18), op(k.bar));
            c.text("\u{E70B}", &rect(x, er.top + s(38), w, s(48)), &self.fonts.big, self.ac(), CENTER);
            c.text("No notebooks yet", &rect(x, er.top + s(94), w, s(28)), &self.fonts.title, k.text, CENTER);
            c.text(
                "Create a new local-first notebook or import any compatible .html or .json notebook.",
                &rect(x + s(32), er.top + s(126), w - s(64), s(24)),
                &self.fonts.ui,
                k.dim,
                CENTER,
            );
            let bw = s(170);
            self.pill(&c, rect(x + (w - bw) / 2, er.top + s(162), bw, s(38)), "\u{E710}", "Create Notebook", Hit::Notes(OP_NEW, 0), true);
            return;
        }

        for (i, nb) in self.notes_lib.iter().enumerate() {
            let r = rect(x, ly + i as i32 * rh, w, rh - s(8));
            if r.bottom < area.top || r.top > area.bottom {
                continue;
            }
            let open_hit = Hit::Notes(OP_OPEN, i);
            let exp_hit = Hit::Notes(OP_EXPORT, i);
            let del_hit = Hit::Notes(OP_REMOVE, i);
            let g = self.glow(open_hit);
            let bg = lerp(k.bar, k.hover, g * 0.65);
            c.round(&r, s(14), op(bg));
            self.hits.push((r, open_hit));

            let ir = rect(r.left + s(14), r.top + (r.bottom - r.top - s(44)) / 2, s(44), s(44));
            c.round(&ir, s(12), op(self.deep()));
            c.text("\u{E70B}", &ir, &self.fonts.icon, 0xffffff, CENTER);

            let tx = ir.right + s(16);
            let tw = (r.right - s(220) - tx).max(s(80));
            c.text(&nb.title, &rect(tx, r.top + s(14), tw, s(24)), &self.fonts.ui, k.text, LEFT);
            let meta = format!(
                "{} page{}  ·  {}",
                nb.pages,
                if nb.pages == 1 { "" } else { "s" },
                format_bytes(nb.size_bytes)
            );
            c.text(&meta, &rect(tx, r.top + s(39), tw, s(18)), &self.fonts.small, k.dim, LEFT);

            let by = r.top + (r.bottom - r.top - s(32)) / 2;
            let del_r = rect(r.right - s(44), by, s(32), s(32));
            let dg = self.glow(del_hit);
            if dg > 0.0 {
                c.round(&del_r, s(8), ((dg * 210.0) as u32) << 24 | 0xe0263c);
            }
            c.text("\u{E711}", &del_r, &self.fonts.tiny, lerp(k.dim, 0xffffff, dg), CENTER);
            self.hits.push((del_r, del_hit));

            let exp_r = rect(del_r.left - s(108), by, s(100), s(32));
            let eg = self.glow(exp_hit);
            c.round(&exp_r, s(8), op(lerp(k.field, k.hover, eg)));
            c.text("Export .html", &exp_r, &self.fonts.small, k.text, CENTER);
            self.hits.push((exp_r, exp_hit));

            let open_r = rect(exp_r.left - s(76), by, s(68), s(32));
            let og = self.glow(open_hit);
            c.round(&open_r, s(8), op(lerp(self.deep(), self.ac(), og)));
            c.text("Open", &open_r, &self.fonts.small, 0xffffff, CENTER);
            self.hits.push((inset(&open_r, 0), open_hit));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_and_splice_offidia_doc_roundtrip() {
        let shell = r#"<html><head><title>x</title></head><body><script type="application/offidia+json" id="offidia-doc">{"format":"offidia/notes","title":"Old"}</script><script>boot()</script></body></html>"#;
        let extracted = extract_offidia_doc_json(shell).unwrap();
        assert!(extracted.contains(r#""title":"Old""#));

        let next = r#"{"format":"offidia/notes","title":"<b>New</b>","pages":[]}"#;
        let spliced = splice_offidia_doc_json(shell, next).unwrap();
        assert!(!spliced.contains("<b>New</b>"));
        assert!(spliced.contains(r"\u003cb>New\u003c/b>"));
        let re_extracted = extract_offidia_doc_json(&spliced).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&re_extracted).unwrap();
        assert_eq!(parsed["title"], "<b>New</b>");
    }

    #[test]
    fn sanitizes_notebook_ids_against_path_traversal() {
        assert_eq!(clean_id("../evil/nb_1-a"), "evilnb_1-a");
        assert!(clean_id("///").starts_with("nb-"));
    }

    #[test]
    fn builds_starter_notebook_json() {
        let j = starter_doc_json("nb-test", "Study Notes");
        let (title, pages) = doc_meta(&j, "fallback");
        assert_eq!(title, "Study Notes");
        assert_eq!(pages, 1);
        let v: serde_json::Value = serde_json::from_str(&j).unwrap();
        assert_eq!(v["templates"][0]["name"], "Weekly meeting notes");
    }
}
