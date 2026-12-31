# Browso v1.3.0 Architecture & Workerization

This document describes the **active** Browso v1.3.0 codebase in `src/`, `setup/`, and `assets/`. The numbered files `01-*.md` through `09-*.md` in this folder are retained as historical v1 multi-crate blueprints (corresponding to `legacy-v1/`).

---

## 1. High-Level Structure

Browso v1.3.0 is a **single self-contained Win32/Rust executable** (`Browso.exe`) paired with a **standalone per-user installer** (`setup/` → `Browso-Setup.exe`). All runtime assets (`blocker.zip`, `notes.zip`, `player/*`, `lang.txt`, extension shims, `icon.png`, `browso.ico`) are embedded directly inside `Browso.exe` via `include_bytes!` / `include_str!` / `winresource`, so `setup/build.rs` and `build.ps1` skip double-embedding them into `Browso-Setup.exe` and `Browso-Portable.zip`.

| Layer | Modules | Responsibility |
|---|---|---|
| **UI & Event Loop** | `main.rs`, `app.rs`, `ui.rs`, `gfx.rs`, `scene.rs`, `intro.rs`, `keys.rs`, `lang.rs` | Win32 message loop, double-buffered GDI+ canvas, 3 UI styles (`Classic`, `Minimal`, `Safari`), 6 color modes, Settings (14 sections), shortcuts, i18n |
| **Web Engine Host** | `engine.rs`, `blocker.rs`, `crx.rs`, `ext.rs`, `inspeksi.rs`, `icon.rs`, `note.rs` | WebView2 COM integration, `TrySuspend` sleeping tabs, EasyList blocker, `.crx` extension shims, favicons, Windows toast notifications |
| **Downloads & Media** | `dl.rs`, `idm.rs`, `media.rs`, `dash.rs`, `player_ui.rs` | WinHTTP `1–16` segment IDM accelerator, HLS + RFC 8216 `AES-128` decryption (Windows CNG), non-DRM MPEG-DASH fMP4 muxer, native Canvas Media Player shelf |
| **Built-In Apps** | `epub_engine.rs`, `epub_ui.rs`, `notes_ui.rs`, `zip_rs.rs` | Zero-HTML pure-Rust EPUB 2.0/3.0 reader + hybrid local-first Browso Notes workspace (`assets/notes.zip`) |
| **Data & Integrations** | `store.rs`, `passwords.rs`, `google.rs`, `sync.rs`, `shell.rs`, `update.rs` | JSON persistence, DPAPI secrets, optional OAuth/Drive sync, Chrome/Edge/Firefox import, auto-update check |
| **Translation** | `translate.rs` | Google Translate batch/quick API, `MutationObserver` SPA support, `<html lang>` auto-skip, bounded 4-worker pool |

---

## 2. Latency & Workerization Design

| Concern | Implementation | Impact |
|---|---|---|
| **Settings & JSON persistence** | `store::save_async()` coalescing background thread (`browso-persist`) + `store::flush_persist()` on `WM_ENDSESSION`, `quit()`, and `WM_DESTROY` | UI-thread toggles/bookmark/library saves never stall on disk I/O; duplicate writes to the same file coalesce atomically (`.tmp` → rename) |
| **Page translation requests** | `translate::enqueue()` bounded 4-worker `mpsc`/condvar pool (`browso-tr-0..3`, queue cap 64) | Eliminates per-request OS thread spawning under auto-translate / `MutationObserver` bursts and queues excess batches instead of failing with `"busy"` |
| **Idle memory for built-in apps** | Pure-Rust Canvas shelves for `browso://player`, `browso://epub`, and `browso://notes` | ~1 MB RAM idle with zero WebView2 startup overhead until a stream or notebook is opened |
| **Tab suspension** | WebView2 `TrySuspend` + configurable sleep/unload timers + awake site list | Cuts background RAM while keeping audio/downloads alive |
| **Installer & portable size** | `setup/build.rs` & `build.ps1` exclude assets already compiled into `Browso.exe` | Saves ~5.07 MB in `Browso-Setup.exe` (−41%) and ~3.78 MB in `Browso-Portable.zip` (−44%) |
| **Favicon fetching** | Bounded 3-thread batch fetcher in `app.rs::load_icons()` | Keeps bookmark disk checks and HTTP fetches off the UI thread |

---

## 3. Data & Privacy Defaults

- **Default download folder:** `<Downloads>\Browso Downloads` (`media::default_dir()`), overrideable in **Settings → Downloads**.
- **Translation rules (`store::Settings`):** `tr_lang` (default target), `tr_auto` (translate all foreign-language sites), `tr_sites` (always translate + subdomains), `tr_never` (never translate + subdomains), `tr_quick` (selection popup).
- **Backward compatibility:** All new fields in `Settings` use `#[serde(default)]` and are covered by `store::tests::app_settings_defaults_backward_compat`.
- **Intentional exclusions:** YouTube downloads remain excluded by `media.rs::refused()`, and DRM-protected media (`SAMPLE-AES`, Widevine/FairPlay/PlayReady, `<ContentProtection>`) is strictly refused.

---

## 4. Build & Verify

```powershell
.\build.ps1 -Test
```

Runs `cargo test --workspace` (unit tests for both `browso` and `browso-setup`), builds optimized stripped release binaries (`opt-level = "s"`, `lto = "thin"`, `panic = "abort"`, `strip = true`), packages `dist\Browso.exe`, `dist\Browso-Setup.exe`, `dist\Browso-Portable.zip`, and writes `dist\SHA256SUMS.txt`.
