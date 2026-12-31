# Browso v1.3.0 — Architecture & Engineering Reference

This document describes the **active** Browso v1.3.0 codebase in `src/`, `setup/`, `assets/`, and `website/`. The numbered specs `01-*.md`–`09-*.md` are archived **v1** multi-crate blueprints corresponding to `legacy-v1/`.

---

## 1. High-Level Topology

Browso v1.3.0 ships as a **single self-contained Win32/Rust executable** (`Browso.exe`, ~6.6 MB) paired with a **per-user single-file installer** (`setup/` → `Browso-Setup.exe`, ~7.0 MB) and a **portable archive** (`Browso-Portable.zip`, ~4.5 MB).

All runtime assets (`blocker.zip`, `notes.zip`, `player/*`, `lang.txt`, extension shims, `icon.png`, `browso.ico`) are compiled directly into `Browso.exe` via `include_bytes!` / `include_str!` / `winresource`. Both `setup/build.rs` and `build.ps1` exclude those already-embedded files so installers and portable zips never double-bundle them.

| Layer | Modules | Responsibility |
|---|---|---|
| **UI & Event Loop** | `main.rs`, `app.rs`, `ui.rs`, `gfx.rs`, `scene.rs`, `intro.rs`, `keys.rs`, `lang.rs` | Win32 message loop, double-buffered GDI+ canvas, 3 UI styles (**`Safari` default**, `Minimal`, `Classic`), 6 color modes (`Auto`, `Light`, `Sepia`, `Nordic`, `Dark`, `Oled`), 12 accent themes, **14 Settings sections** (4 groups), shortcuts, 8 UI languages (incl. RTL Arabic) |
| **Web Engine Host** | `engine.rs`, `blocker.rs`, `crx.rs`, `ext.rs`, `inspeksi.rs`, `icon.rs`, `note.rs` | WebView2 COM integration, `TrySuspend` sleeping tabs, Ephemeral tabs (`Ctrl+Shift+E`), EasyList/EasyPrivacy blocker, `.crx`/unpacked extensions, favicons, Windows toast notifications |
| **Downloads & Media** | `dl.rs`, `idm.rs`, `media.rs`, `dash.rs`, `player_ui.rs` | WinHTTP `1–16` parallel segment IDM accelerator (`dl:` prefix), HLS + RFC 8216 `AES-128` decryption (Windows CNG), pure-Rust non-DRM MPEG-DASH (`.mpd`) downloader & fMP4 muxer, native Canvas Media Player shelf |
| **Built-In Apps** | `epub_engine.rs`, `epub_ui.rs`, `notes_ui.rs`, `zip_rs.rs` | Zero-HTML pure-Rust EPUB 2.0/3.0 library & paginated reader (Apple Books two-page spread, Unicode/Devanagari shaping) + hybrid local-first **Browso Notes** workspace (`assets/notes.zip`, English + OS emoji, templates & `/templates`) |
| **Translation** | `translate.rs` | Whole-site **Auto-Translate** (22 languages, main pages + subpages + SPA `MutationObserver`), `<html lang>` same-language silent skip, quick translate on selection, bounded 4-worker pool |
| **Data & Integrations** | `store.rs`, `passwords.rs`, `google.rs`, `sync.rs`, `shell.rs`, `update.rs` | Atomic JSON persistence (`browso-persist`), DPAPI secrets, optional OAuth/Google Drive sync, Chrome/Edge/Firefox import, GitHub Releases updater (`Browso-Setup.exe`) |

---

## 2. Internal Pages (`10`) & Settings Sections (`14`)

### Built-In Pages (`Page::INTERNAL`)
- `browso://home` — Start page (Safari glass capsule, squircle Favorites, Privacy Report glass card, Living Crater / Ember / Aurora / custom wallpapers)
- `browso://settings` — 14 live-searchable sections across 4 groups
- `browso://downloads` — IDM-style download manager (`+ New URL`, pause/resume/cancel, Play/Open/Folder)
- `browso://player` — Native Canvas Media Player shelf (`MP4`, `HLS`, `DASH`) → hands off to compact WebView2 player
- `browso://epub` — Pure-Rust EPUB 2.0/3.0 bookshelf & reader
- `browso://notes` — Native Canvas Browso Notes shelf → hands off to trimmed `notes.browso.local` editor
- `browso://history`, `browso://bookmarks`, `browso://extensions`, `browso://memory`

### Settings Groups (`store::Settings`, all new fields `#[serde(default)]`)
- **Everyday:** `General`, `Appearance` (*Color mode + UI style card first, 12 circular accent dots card, grouped Wallpaper card, Window*), `Tabs` (*incl. Ephemeral tabs*), `Downloads` (*IDM `1–16` connections, `dl:` auto-open, auto-play completed media, Media Grabber*), `Translation` (*default language across 22 options, Auto-Translate all sites, quick translate, Always/Never site lists*)
- **Built-in Apps:** `Media Player` (*volume `25–150%`, speed `0.75–2×`, fit `Fit/Fill/16:9/4:3`, loop, autoplay, history clear, reset defaults*), `EPUB Reader` (*Serif/Sans/Mono, `15–26px`, spacing, two-page spread — live updates open books*), `Notes` (*storage stats, templates overview, folder shortcut*)
- **Protection:** `Privacy`, `DNS` (DoH presets + `dns:` custom resolver)
- **More:** `Performance`, `Shortcuts`, `Account and data`, `About` (*"What's inside Browso" overview*)

---

## 3. Latency & Workerization Design

| Concern | Implementation | Impact |
|---|---|---|
| **JSON persistence** | `store::save_async()` coalescing background thread (`browso-persist`) + `store::flush_persist()` on `quit()`, `WM_ENDSESSION`, and `WM_DESTROY` | UI-thread toggles, bookmarks, and library writes never stall on disk I/O; duplicate writes coalesce atomically (`.tmp` → rename) |
| **Translation bursts** | `translate::enqueue()` bounded 4-worker FIFO pool (`browso-tr-0..3`, queue cap `64`) | Zero per-request OS thread spawn under Auto-Translate / `MutationObserver` bursts; queues excess requests cleanly instead of failing with `"busy"` |
| **Idle built-in app RAM** | Pure-Rust Canvas shelves for `browso://player`, `browso://epub`, and `browso://notes` | ~1 MB RAM idle with zero WebView2 startup cost until a stream or notebook is opened |
| **Background web tabs** | WebView2 `TrySuspend` + sleep/unload timers + awake site list + one-click Douse | Drops idle memory while keeping audio and active downloads running |
| **Installer & portable size** | `setup/build.rs` & `build.ps1` skip assets already embedded in `Browso.exe` | Cuts `Browso-Setup.exe` by ~5.07 MB (−41%) and `Browso-Portable.zip` by ~3.78 MB (−44%) |
| **Favicon fetching** | Bounded 3-thread batch fetcher in `app.rs::load_icons()` | Keeps disk freshness checks and HTTP fetches off the UI thread |

---

## 4. Security, Privacy & Intentional Exclusions

- **Default download folder:** `<Downloads>\Browso Downloads` (`media::default_dir()`).
- **Local-first storage:** Zero Browso telemetry or accounts. Secrets protected with Windows DPAPI (`CryptProtectData`).
- **Ephemeral & Private tabs:** Never write history, download records, or cookies to disk.
- **Strict exclusions:** YouTube downloads remain excluded by `media.rs::refused()`. DRM-protected media (`SAMPLE-AES`, Widevine/FairPlay/PlayReady, `<ContentProtection>`) is strictly refused.
- **Third-party notice:** `Browso Notes` (`assets/notes.zip`) is adapted from [offidia](https://github.com/cr545l/offidia) (Twemoji assets removed in favor of OS emoji). Verify upstream `LICENSE` before redistributing publicly.

---

## 5. Build, Test, CI & Website

```powershell
# Local: Clippy, 95 unit tests, release build, installer, portable ZIP & SHA256SUMS.txt
cargo clippy --workspace --all-targets -- -D warnings
.\build.ps1 -Test

# Cloudflare OAuth Worker unit tests (5/5)
node server/test.mjs
```

- **Repository:** `https://github.com/Charteredprofessionals/browso-standalone` (public, MIT)
- **CI Workflow (`.github/workflows/ci.yml`):** Enforces strict `cargo clippy --workspace --all-targets -- -D warnings`, `.\build.ps1 -Test`, `SHA256SUMS.txt` verification, uploads `browso-windows-x64`, and publishes GitHub Releases automatically on `v*` tags (`default_workflow_permissions: write`).
- **Website (`.github/workflows/pages.yml`):** 3-page static site in `website/` (`index.html`, `guide.html`, `privacy.html`, shared `site.css` + `theme.js` whole-site theming, real `1440×860` screenshots) live at `https://charteredprofessionals.github.io/browso-standalone/`.
