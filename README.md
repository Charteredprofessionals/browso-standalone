# Browso v1.3.0

[![Website](https://img.shields.io/badge/Website-GitHub%20Pages-2563eb?style=flat-square)](https://charteredprofessionals.github.io/browso-standalone/)
[![Release](https://img.shields.io/badge/Release-v1.3.0-10b981?style=flat-square)](https://github.com/Charteredprofessionals/browso-standalone/releases/tag/v1.3.0)
[![License: MIT](https://img.shields.io/badge/License-MIT-10b981?style=flat-square)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-06b6d4?style=flat-square)](Cargo.toml)
[![Rust](https://img.shields.io/badge/Rust-1.82%2B-f97316?style=flat-square)](Cargo.toml)

**Browso** is a fast, self-contained native Windows browser built in Rust, Win32/GDI+, and WebView2 — shipping with an IDM-style multi-segment downloader, HLS (including AES-128) & non-DRM DASH grabber/player, pure-Rust EPUB 2.0/3.0 reader, local-first Browso Notes workspace, and whole-site Auto-Translate.

**Website:** [charteredprofessionals.github.io/browso-standalone](https://charteredprofessionals.github.io/browso-standalone/) · **Guide:** [User Guide](https://charteredprofessionals.github.io/browso-standalone/guide.html) · **Privacy:** [Privacy Policy](https://charteredprofessionals.github.io/browso-standalone/privacy.html) · **Downloads:** [v1.3.0 Release](https://github.com/Charteredprofessionals/browso-standalone/releases/tag/v1.3.0)

---

## Highlights

- **Native Win32/GDI+ Browser Chrome:** Double-buffered rendering, vertical or horizontal tabs, tab groups, pinned tabs, **Ephemeral tabs** (`Ctrl+Shift+E`), `TrySuspend` sleeping tabs, Reader mode, live page zoom, and **3 switchable UI styles** (`Classic`, `Minimal`, `Safari` macOS Sequoia glass) across **6 color modes** (`Auto`, `Light`, `Sepia`, `Nordic`, `Dark`, `Oled`) and 12 accent themes.
- **IDM-Style Download Accelerator (`browso://downloads`, `Ctrl+J`):** Configurable `1–16` parallel WinHTTP byte-range connections, pause/resume/cancel, live per-segment progress, speed meter, `dl:<url>` address prefix, and optional auto-play of completed media.
- **Media Grabber & Player (`browso://player`):** Native Rust Canvas home shelf (~1 MB RAM idle) + compact WebView2 player supporting MP4, MKV, WebM, MOV, AVI, MP3, FLAC, WAV, SRT/VTT/ASS subtitles, EQ, WebAudio gain boost (up to 150%), HLS (`.m3u8` incl. RFC 8216 `AES-128` via Windows CNG), and non-DRM MPEG-DASH (`.mpd` with fMP4 muxing). *(DRM and YouTube downloads remain intentionally excluded.)*
- **Pure-Rust EPUB Reader (`browso://epub`):** Zero-HTML, zero-JS EPUB 2.0 & 3.0 library shelf and paginated reader with cover art extraction, Apple Books two-page spread, Serif/Sans/Mono typography, Unicode/Devanagari shaping, TOC, bookmarks, and full-text search.
- **Browso Notes (`browso://notes`):** Native Rust shelf + local-first block & database workspace (`assets/notes.zip`, English + OS emoji) with 9 database views, formulas, Mermaid, LaTeX, built-in & custom page templates (`/templates`), live 5-theme sync, and `.html` import/export.
- **Auto-Translate Websites (`Settings → Translation`):** Save a default target language (22 languages), auto-translate main pages, subpages, and dynamic SPA updates automatically (silently skipping pages whose `<html lang>` already matches), with per-site **Always translate** / **Never translate** lists and quick-translate on selection.
- **Privacy, Extensions & Sync:** Built-in ad & tracker blocker (`assets/blocker.zip`), DNS-over-HTTPS (`dns:`), Chrome `.crx`/unpacked extensions, Chrome/Edge/Firefox bookmark & CSV password import, DPAPI token protection, and optional Google Drive sync.

---

## Internal Pages

| URL | Purpose |
|---|---|
| `browso://home` | Start page with clock, greeting, Favorites/Bookmarks, Privacy Report |
| `browso://settings` | 14 categorized live settings across 4 groups with search filter |
| `browso://downloads` | IDM-style download manager & segment progress |
| `browso://player` | Native Media Player shelf & streaming player |
| `browso://epub` | Pure-Rust EPUB 2.0 & 3.0 library and reader |
| `browso://notes` | Local-first Browso Notes shelf and editor |
| `browso://history` | Browsing history |
| `browso://bookmarks` | Bookmarks & folders manager |
| `browso://extensions` | Chrome `.crx` and unpacked extension manager |
| `browso://memory` | Live tab/process memory monitor |

---

## Workspace Layout

| Path | Responsibility |
|---|---|
| `src/` | Active Browso v1.3.0 Rust binary (`app.rs`, `ui.rs`, `engine.rs`, `store.rs`, `dl.rs`, `idm.rs`, `media.rs`, `dash.rs`, `epub_engine.rs`, `epub_ui.rs`, `player_ui.rs`, `notes_ui.rs`, `translate.rs`, etc.) |
| `setup/` | Standalone single-file animated per-user installer (`Browso-Setup.exe`) with atomic rollback |
| `assets/` | Bundled static assets compiled directly into `Browso.exe` via `include_bytes!` / `include_str!` |
| `docs/` | Architecture overview ([docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)) and v1 historical design blueprints |
| `server/` | Cloudflare Worker for optional Google OAuth token exchange |
| `website/` | Static GitHub Pages website |
| `legacy-v1/` | Archived v1 multi-crate prototype source (build cache removed) |

---

## Building from Source (Windows 10/11 x64)

Prerequisites: **Rust 1.82+** (MSVC toolchain), **PowerShell 5.1+**, and **Microsoft Edge WebView2 Evergreen Runtime**.

```powershell
.\build.ps1 -Test
```

Outputs in `dist/`:
- `Browso.exe` — self-contained browser executable (all runtime assets embedded)
- `Browso-Setup.exe` — single-file per-user installer (no admin required, deduplicated payload)
- `Browso-Portable.zip` — portable archive with `data/` directory next to `Browso.exe`
- `SHA256SUMS.txt` — SHA-256 checksums for all artifacts

---

## License & Third-Party Notices

- Browso is licensed under the **MIT License** — see [LICENSE](LICENSE).
- `Browso Notes` (`assets/notes.zip`) is adapted from the single-file [offidia](https://github.com/cr545l/offidia) editor (Twemoji assets removed in favor of native OS emoji). Verify the upstream `offidia` repository `LICENSE` before public redistribution.
