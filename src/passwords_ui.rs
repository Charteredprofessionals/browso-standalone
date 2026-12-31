//! Native DPAPI-encrypted local Password Vault (`browso://passwords`).
//! Renders instantly on `Canvas` with zero WebView2 startup overhead, adapting cleanly
//! across `Safari`, `Minimal`, and `Classic` UI styles and all 6 color modes.
//! Credentials are stored exclusively encrypted via Windows DPAPI in `<dir>/vault.bin`.

use windows::Win32::Foundation::RECT;

use crate::passwords::{self, VaultEntry};
use super::*;
use super::ui::{inset, lerp, op};

pub(super) const OP_ADD: u8 = 0;
pub(super) const OP_IMPORT_CSV: u8 = 1;
pub(super) const OP_COPY_USER: u8 = 2;
pub(super) const OP_COPY_PASS: u8 = 3;
pub(super) const OP_REVEAL: u8 = 4;
pub(super) const OP_DELETE: u8 = 5;
pub(super) const OP_CLEAR_SEARCH: u8 = 6;
pub(super) const OP_SEARCH: u8 = 7;

const MASK_TEXT: &str = "••••••••";
const SECURITY_LINE: &str = "WINDOWS DPAPI ENCRYPTED  ·  STORED LOCALLY IN VAULT.BIN  ·  ZERO CLOUD SYNC";

fn display_origin(origin: &str) -> String {
    let trimmed = origin.trim();
    let h = host_of(trimmed);
    if !h.is_empty() {
        h.to_string()
    } else {
        trimmed.trim_end_matches('/').to_string()
    }
}

fn entry_matches(entry: &VaultEntry, words: &[String]) -> bool {
    if words.is_empty() {
        return true;
    }
    let origin = entry.origin.to_lowercase();
    let user = entry.username.to_lowercase();
    words.iter().all(|w| origin.contains(w.as_str()) || user.contains(w.as_str()))
}

impl App {
    pub(super) fn load_vault(&mut self) {
        self.vault = passwords::load_vault(&self.dir);
        self.vault_reveal = None;
    }

    pub(super) fn save_vault(&self) {
        if !self.private {
            let _ = passwords::save_vault(&self.dir, &self.vault);
        }
    }

    pub(super) fn upsert_vault_login(&mut self, origin: String, username: String, password: String) {
        passwords::upsert_entry(&mut self.vault, origin, username, password);
        self.vault_reveal = None;
        self.save_vault();
    }

    pub(super) fn vault_act(&mut self, op: u8, idx: usize) {
        match op {
            OP_ADD => self.open_add_vault(),
            OP_IMPORT_CSV => {
                if let Some(path) = crate::pick_csv(self.hwnd) {
                    match std::fs::read(&path).ok().and_then(|raw| passwords::read(&raw)) {
                        Some((logins, skipped)) if !logins.is_empty() => {
                            let changed = passwords::merge_imported(&mut self.vault, logins);
                            self.vault_reveal = None;
                            self.save_vault();
                            let detail = if skipped > 0 {
                                format!(
                                    "{changed} login{} saved to your DPAPI vault ({skipped} row{} skipped).\n\nDelete the plaintext CSV file so no one else can read it.",
                                    if changed == 1 { "" } else { "s" },
                                    if skipped == 1 { "" } else { "s" },
                                )
                            } else {
                                format!(
                                    "{changed} login{} saved to your DPAPI vault.\n\nDelete the plaintext CSV file so no one else can read it.",
                                    if changed == 1 { "" } else { "s" },
                                )
                            };
                            self.modals.push(Modal::Msg(detail));
                        }
                        _ => {
                            self.modals.push(Modal::Msg(
                                "No valid website logins were found in that CSV file.".into(),
                            ));
                        }
                    }
                }
            }
            OP_COPY_USER => {
                if let Some(entry) = self.vault.get(idx) {
                    if !entry.username.is_empty() && passwords::copy_to_clipboard(self.hwnd, &entry.username) {
                        self.tell("Username copied".into(), display_origin(&entry.origin), None);
                    }
                }
            }
            OP_COPY_PASS => {
                if let Some(entry) = self.vault.get(idx) {
                    if passwords::copy_to_clipboard(self.hwnd, &entry.password) {
                        self.tell("Password copied".into(), display_origin(&entry.origin), None);
                    }
                }
            }
            OP_REVEAL => {
                if let Some(entry) = self.vault.get(idx) {
                    if self.vault_reveal.as_deref() == Some(entry.id.as_str()) {
                        self.vault_reveal = None;
                    } else {
                        self.vault_reveal = Some(entry.id.clone());
                    }
                }
            }
            OP_DELETE => {
                if idx < self.vault.len() {
                    let removed = self.vault.remove(idx);
                    if self.vault_reveal.as_deref() == Some(removed.id.as_str()) {
                        self.vault_reveal = None;
                    }
                    self.save_vault();
                }
            }
            OP_CLEAR_SEARCH => {
                self.clear_seek();
                self.scroll = 0;
            }
            OP_SEARCH => {
                self.focus_seek();
            }
            _ => {}
        }
    }

    pub(super) fn paint_vault(&mut self, buf: &Surface) {
        let c = Canvas::new(buf);
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let safari = self.safari_ui();
        let minimal = self.minimal_ui();
        let ac = self.ac();
        let area = self.content;
        c.fill(&area, k.page);

        let w = s(860).min(area.right - s(40));
        let x = (area.right - w) / 2;
        let total = self.vault.len();
        let query = self.seek.trim().to_lowercase();
        let words: Vec<String> = query.split_whitespace().map(str::to_string).collect();
        let searching = !words.is_empty();
        let filtered: Vec<usize> = self
            .vault
            .iter()
            .enumerate()
            .filter(|(_, e)| entry_matches(e, &words))
            .map(|(i, _)| i)
            .collect();
        let shown = filtered.len();

        let show_seek = self.seek_shown();
        let pin = if show_seek { s(48) } else { 0 };
        let from = self.hits.len();
        let rh = s(86);
        let strip_h = s(38);
        let empty_h = s(198);
        let content_h = if total == 0 || shown == 0 { empty_h } else { shown as i32 * rh };
        self.scroll_max = (pin + s(134) + strip_h + content_h + s(24) - (area.bottom - area.top)).max(0);
        let y0 = area.top + pin + s(20) - self.scroll;

        let sub = if total == 0 {
            "Local DPAPI-encrypted password vault".to_string()
        } else if searching {
            format!("{shown} of {total} login{} matching search", if total == 1 { "" } else { "s" })
        } else if total == 1 {
            "1 saved login  ·  DPAPI encrypted on this device".to_string()
        } else {
            format!("{total} saved logins  ·  DPAPI encrypted on this device")
        };

        let compact_hdr = w < s(560);
        let add_lbl = if compact_hdr { "Add" } else { "+ Add Login" };
        let imp_lbl = if compact_hdr { "Import" } else { "Import CSV" };
        let add_w = c.text_width(add_lbl, &self.fonts.semi) + s(48);
        let imp_w = c.text_width(imp_lbl, &self.fonts.semi) + s(46);
        let bw = add_w + imp_w + s(18);

        self.hero(&c, rect(x, y0, w, s(88)), "Passwords", &sub, bw);
        let right = x + w - s(20);
        let add_glyph = if compact_hdr { "\u{E710}" } else { "" };
        self.pill(&c, rect(right - add_w, y0 + s(25), add_w, s(38)), add_glyph, add_lbl, Hit::Vault(OP_ADD, 0), true);
        self.pill(&c, rect(right - add_w - s(8) - imp_w, y0 + s(25), imp_w, s(38)), "\u{E8E5}", imp_lbl, Hit::Vault(OP_IMPORT_CSV, 0), false);

        // Security metadata strip matching Safari / Minimal / Classic geometry
        let fy = y0 + s(100);
        let fr = rect(x, fy, w, strip_h - s(8));
        let strip_rad = s(if safari { 12 } else if minimal { 6 } else { 10 });
        if safari {
            c.round(&fr, strip_rad, op(lerp(k.hover, k.dim, 0.08)));
            c.round(&inset(&fr, 1), (strip_rad - 1).max(2), op(lerp(k.bar, k.field, 0.55)));
        } else if minimal {
            c.round(&fr, strip_rad, op(k.hover));
            c.round(&inset(&fr, 1), (strip_rad - 1).max(2), op(k.bar));
        } else {
            c.round(&fr, strip_rad, op(k.hover));
            c.round(&inset(&fr, 1), (strip_rad - 1).max(2), op(k.field));
        }
        c.text(SECURITY_LINE, &fr, &self.fonts.tiny, k.dim, CENTER);

        let y1 = fy + strip_h + s(6);
        if total == 0 {
            let er = rect(x, y1, w, empty_h);
            self.empty(&c, er, "\u{E72E}", "No saved passwords yet — add a login or import a CSV export");
            let aw = c.text_width("+ Add Login", &self.fonts.semi) + s(44);
            let iw = c.text_width("Import CSV", &self.fonts.semi) + s(48);
            let bx = x + (w - aw - iw - s(10)) / 2;
            let by = er.top + s(138);
            self.pill(&c, rect(bx, by, aw, s(36)), "", "+ Add Login", Hit::Vault(OP_ADD, 0), true);
            self.pill(&c, rect(bx + aw + s(10), by, iw, s(36)), "\u{E8E5}", "Import CSV", Hit::Vault(OP_IMPORT_CSV, 0), false);
        } else if shown == 0 {
            let er = rect(x, y1, w, s(184));
            self.empty(&c, er, "\u{E721}", "No saved logins match your search");
            let cw = c.text_width("Clear Search", &self.fonts.semi) + s(48);
            self.pill(&c, rect(x + (w - cw) / 2, er.top + s(132), cw, s(36)), "\u{E8BB}", "Clear Search", Hit::Vault(OP_CLEAR_SEARCH, 0), false);
        } else {
            let compact_row = w < s(680);
            for (row_i, &orig_idx) in filtered.iter().enumerate() {
                let r = rect(x, y1 + row_i as i32 * rh, w, rh - s(10));
                if r.top > area.bottom {
                    break;
                }
                if r.bottom < area.top {
                    continue;
                }
                let entry = self.vault[orig_idx].clone();
                let revealed = self.vault_reveal.as_deref() == Some(entry.id.as_str());
                let rev_hit = Hit::Vault(OP_REVEAL, orig_idx);
                let user_hit = Hit::Vault(OP_COPY_USER, orig_idx);
                let pass_hit = Hit::Vault(OP_COPY_PASS, orig_idx);
                let del_hit = Hit::Vault(OP_DELETE, orig_idx);
                let g = self.glow(rev_hit)
                    .max(self.glow(user_hit))
                    .max(self.glow(pass_hit))
                    .max(self.glow(del_hit));
                self.card(&c, &r, g);

                let cy = (r.top + r.bottom) / 2;
                self.chip(&c, r.left + s(16), cy, s(42), "\u{E72E}");

                // Right action cluster (adaptive: full pills when wide, crisp icon buttons when narrow)
                let mut end = r.right - s(14);
                let del_r = rect(end - s(32), cy - s(16), s(32), s(32));
                let dg = self.glow(del_hit);
                if dg > 0.0 {
                    c.round(&del_r, s(if safari { 16 } else if minimal { 6 } else { 9 }), ((dg * 215.0) as u32) << 24 | 0xe0263c);
                }
                c.text("\u{E74D}", &del_r, &self.fonts.icon, lerp(k.dim, 0xffffff, dg), CENTER);
                self.hits.push((del_r, del_hit));
                end -= s(38);

                if compact_row {
                    self.button(&c, rect(end - s(32), cy - s(16), s(32), s(32)), "\u{E8C8}", pass_hit, true, Some(k.text));
                    end -= s(36);
                    self.button(&c, rect(end - s(32), cy - s(16), s(32), s(32)), "\u{E77B}", user_hit, !entry.username.is_empty(), Some(k.dim));
                    end -= s(36);
                    let eye = if revealed { "\u{ED1A}" } else { "\u{E890}" };
                    self.button(&c, rect(end - s(32), cy - s(16), s(32), s(32)), eye, rev_hit, true, Some(if revealed { ac } else { k.dim }));
                    end -= s(40);
                } else {
                    let pw = c.text_width("Copy Pass", &self.fonts.semi) + s(46);
                    self.pill(&c, rect(end - pw, cy - s(16), pw, s(32)), "\u{E8C8}", "Copy Pass", pass_hit, false);
                    end -= pw + s(6);

                    let uw = c.text_width("Copy User", &self.fonts.semi) + s(46);
                    self.pill(&c, rect(end - uw, cy - s(16), uw, s(32)), "\u{E77B}", "Copy User", user_hit, false);
                    end -= uw + s(6);

                    let (rev_glyph, rev_lbl) = if revealed { ("\u{ED1A}", "Hide") } else { ("\u{E890}", "Reveal") };
                    let rw = c.text_width(rev_lbl, &self.fonts.semi) + s(46);
                    self.pill(&c, rect(end - rw, cy - s(16), rw, s(32)), rev_glyph, rev_lbl, rev_hit, revealed);
                    end -= rw + s(12);
                }

                // Credential text stack: origin, username, masked/revealed password
                let tx = r.left + s(72);
                let tw = (end - tx).max(s(60));
                let origin_label = display_origin(&entry.origin);
                let user_label = if entry.username.is_empty() { "(no username)" } else { entry.username.as_str() };
                let pass_label = if revealed { entry.password.as_str() } else { MASK_TEXT };

                c.text(&origin_label, &rect(tx, r.top + s(10), tw, s(21)), &self.fonts.bold, k.text, LEFT);
                c.text(user_label, &rect(tx, r.top + s(32), tw, s(18)), &self.fonts.small, k.dim, LEFT);
                let pass_fg = if revealed { ac } else { k.dim };
                c.text(pass_label, &rect(tx, r.top + s(50), tw, s(18)), &self.fonts.small, pass_fg, LEFT);
            }
        }

        // Pinned live search bar stays on top while rows scroll smoothly underneath.
        if show_seek {
            let b = self.seek_rect();
            let end = b.bottom + s(8);
            for (r, _) in &mut self.hits[from..] {
                r.top = r.top.max(end);
            }
            c.fill(&RECT { bottom: end, ..area }, k.page);
            self.paint_seek_box(&c, b, "Search origin or username…");
        }
    }
}
