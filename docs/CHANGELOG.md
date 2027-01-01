# Changelog — Browso

All notable changes to the standalone Browso browser are documented here.

---

## [1.4.4] — 2027-01-02

**Release:** https://github.com/Charteredprofessionals/browso-standalone/releases/tag/v1.4.4  
**Website:** https://charteredprofessionals.github.io/browso-standalone/

### Added
- **WASAPI Loopback Web/System Audio Recording (`src/recorder.rs`, `src/recorder_ui.rs`):** Native MP4 recorder now captures real-time system/web audio via `AUDCLNT_STREAMFLAGS_LOOPBACK` and encodes H.264 + AAC (`192 kbps` stereo, `44.1/48 kHz`, silence-padded for A/V lock) directly into `IMFSinkWriter`. Added an **`Audio: On/Off`** toggle pill and a zero-PowerShell **Windows Audio Output Device Picker** (`IMMDeviceEnumerator` + registry friendly name).
- **Zero-Base64 WebView2 `SharedBuffer` IPC (`src/engine.rs`, `src/recorder_ui.rs`, `assets/recorder/recorder.js`):** Streams raw WebM chunks over a `4 MB` `ICoreWebView2Environment12::CreateSharedBuffer` mapping with ack-synchronized doorbell IPC (automatic base64 fallback on older runtimes).
- **4-Worker Parallel HLS & DASH Segment Fetcher (`src/media.rs`, `src/dash.rs`):** Downloads HLS (incl. AES-128 with shared key cache) and non-DRM DASH VOD segments concurrently to disk temp slots (`Drop` cleanup guard), then concatenates in strict index order via a `128 KB` `BufWriter`.
- **Page-Level `fetch`/`XHR`/SPA Manifest Hook & Subtitle Sniffing (`src/engine.rs`, `src/media.rs`, `src/app.rs`):** Detects JS-fetched `.m3u8`/`.mpd` manifests, `<track>` / `.vtt` / `.srt` subtitles (auto-forwarded via `&sub=` into `browso://player`), and SPA `pushState`/`replaceState`/`popstate` navigation.
- **Media Player Polish (`assets/player/`, `src/player_ui.rs`):** Added a live 24-bar **WebAudio Canvas Audio Visualizer**, **A–B Loop** with amber seek-bar highlight, auto-loading `?sub=` tracks, and one-click **Subtitle Cue Translation** powered by Browso's native `src/translate.rs` (22 languages, defaulting to `?trLang=`).

### Fixed
- **Recorder Save Reliability (`src/recorder.rs`, `src/recorder_ui.rs`, `src/app.rs`, `assets/recorder/recorder.js`):** Fixed non-monotonic video timestamps, added hardware→software H.264 MFT fallback, `ftyp` + `moov` MP4 validation, corrupt-file cleanup on error, `finalize_blocking()` join on `App::quit()`, `await audioCtx.resume()`, audio-aware MIME picking, persistent `128 KB` `BufWriter<File>`, and `window.__browsoRecError(msg)` reporting.

### Changed
- **`128 KB` I/O Buffers (`src/idm.rs`, `src/media.rs`, `src/recorder_ui.rs`):** Doubled read/write streaming buffers from `64 KB` to `128 KB` (`BufWriter::with_capacity(128 * 1024, ...)`).

---

## [1.4.3] — 2027-01-01

**Release:** https://github.com/Charteredprofessionals/browso-standalone/releases/tag/v1.4.3  
**Website:** https://charteredprofessionals.github.io/browso-standalone/

### Fixed
- **Profile Menu Banner & Copy (`src/ui.rs`, `assets/lang.txt`):** Widened `Modal::ProfileMenu` from `260` to `320` logical px, clamped `Look::Banner` title/subtitle text bounds to `r.right - s(10)`, and updated the subtitle across all 7 languages to `"Separate bookmarks, history & settings"` (eliminating English truncation and stale `"and account"` wording).

---

## [1.4.2] — 2027-01-01

**Release:** https://github.com/Charteredprofessionals/browso-standalone/releases/tag/v1.4.2  
**Website:** https://charteredprofessionals.github.io/browso-standalone/

### Changed
- **Safari / macOS Sequoia Translate Popover:** Split the tall 28-row Translate menu (`src/ui.rs`, `src/app.rs`) into a compact `Look::Slim` popover (`310` logical px: `Translate page`, site Always/Never toggles, `Auto-translate all websites`, `Quick translate on selection`, and `Target language ›`) plus a dedicated `Modal::TranslateLangs` 2-column `Look::Half` picker (`360` logical px) with leading macOS-style checkmarks for all 22 target languages.
- **Local-First Account & OAuth Cleanup:** Removed upstream Madify's hardcoded Google OAuth `CLIENT_ID` and Cloudflare Worker `SERVER` from `src/google.rs` (default builds stay strictly local-first with no third-party sign-in UI or Drive sync note in **Settings → Account and data**). Renamed `madify-sync.json` → `browso-sync.json` (`src/sync.rs`) and `madifysync8b3f1` → `browsosync8b3f1` (`src/google.rs`).

---

## [1.4.1] — 2027-01-01

**Release:** https://github.com/Charteredprofessionals/browso-standalone/releases/tag/v1.4.1  
**Website:** https://charteredprofessionals.github.io/browso-standalone/

### Added
- **Dual-Engine Screen Recorder (`browso://recorder`):** Combines a pure-Rust zero-ffmpeg H.264 `.mp4` engine (`src/recorder.rs`, Win32 GDI `BitBlt` + `Win32_Media_MediaFoundation` `IMFSinkWriter`, `30`/`60 FPS`, `4`/`8`/`16 Mbps`, multi-monitor, cursor overlay) with an origin-gated WebView2 `getDisplayMedia` + `MediaRecorder` mini-app (`assets/recorder/`, `https://recorder.browso.local`) supporting tab/window/screen capture, system audio + microphone mixing, and chunked `.webm` streaming directly into Browso Downloads and `browso://player`.

### Fixed
- **Chrome-Style Split View:** Fixed `paint_pane()` (`src/ui.rs`) so inactive split panes bind `self.active` to their own tab index (resolving mismatched `History`/`Memory`/`Bookmarks` content); added `30px` per-pane Chrome-style header strips with `2px` active focus indicator, `⇄` Swap sides, `×` Close split, and stationary focus switching (`split_flipped` in `src/app.rs`).

### Changed
- **Website (`website/`):** Updated `index.html`, `guide.html`, and `privacy.html` to `v1.4.1` with fresh screenshots (`Aurora Glass` New Tab, `Screen Recorder`, `Chrome Split View`, `Command Palette`, `Password Vault`, and `Appearance` wallpaper picker).

---

## [1.4.0] — 2027-01-01

**Release:** https://github.com/Charteredprofessionals/browso-standalone/releases/tag/v1.4.0  
**Website:** https://charteredprofessionals.github.io/browso-standalone/

### Added
- **Default Curated Wallpapers (`assets/wallpapers/`):** Shipped three widescreen hero wallpapers embedded into `Browso.exe` — **Aurora Glass** (new default), **Alpine Dawn**, and **Obsidian Ember** — displayed first in **Settings → Appearance → Wallpaper** and the start-page `Wallpaper` picker (with `Show all` revealing procedural scenes, custom image, and plain mode).
- **Restart-Safe IDM Downloads & Global Speed Limit:** Added atomic `.part.browso-dl` JSON checkpoints (`src/idm.rs`, `src/dl.rs`), crash/restart resume queued paused on startup, and a global token-bucket bandwidth cap (`Unlimited | 512 KB/s | 1 MB/s | 5 MB/s | 10 MB/s`) in **Settings → Downloads**.
- **Native Password Vault (`browso://passwords`):** DPAPI-encrypted local `<dir>/vault.bin` store (`src/passwords.rs`, `src/passwords_ui.rs`) with live search, masked/revealed passwords, one-click copy, CSV import, and a native 3-field `Add Login` dialog (`ES_PASSWORD` masking).
- **Highlight → Save to Browso Notes:** XSS-safe `callout` clipper (`src/notes_clip.rs`) wired to the web page right-click menu, the EPUB Reader toolbar (`Note` chip), and the Command Palette.
- **Command Palette (`Ctrl+K`):** Pure-Rust Spotlight-style fuzzy launcher (`src/palette_ui.rs`) across open tabs, actions, built-in pages, Settings sections, EPUB books, Notes notebooks, bookmarks, and history, with `dl:`, `dns:`, and `>` prefixes.
- **Side-by-Side Split View:** Dual-pane horizontal layout with draggable `6px` divider supporting WebView2 and native Canvas pages on either side (toggle from the Safari Main Menu, Tab right-click menu, or `Ctrl+K`).
- **SmartScreen & Signing Hook:** Added `docs/SIGNING_AND_SMARTSCREEN.md` and an optional `BROWSO_SIGN_PFX` / `BROWSO_SIGN_PASS` signing step in `build.ps1` (no-op when unset).

### Changed
- **Safari / macOS Sequoia Popup Menus:** Redesigned the `⋮` Main Menu and popups (`src/ui.rs`) with rounded popover chrome, macOS accent hover pills, compact 2-column built-in apps (including `Passwords` and `Split view`), capsule `Zoom` stepper, inset hairline dividers, and a rounded memory status footer.
- **Transparent Auto-Hiding Media Player Bars:** Made the Media Player top header and bottom control bars float transparently with soft dark vignette gradients and frosted pills over full-bleed video, auto-hiding after 2.4s of inactivity (`assets/player/player.css`, `assets/player/player.js`).

### Fixed
- **Google Auto-Translate Exclusion:** Stopped `Settings::tr_auto_match()` (`src/store.rs`) from triggering automatic background `translate.googleapis.com` requests on Google Search, `/sorry`, sign-in, consent, and reCAPTCHA pages.
- **Narrow Split View Settings Cards:** Fixed `set_pick()` (`src/ui.rs`) wrapping segmented pickers inside full-height rounded cards with proper `last_row` fill colors, eliminating black corner squares at row seams.

---

## [1.3.0] — 2027-01-01

**Release:** https://github.com/Charteredprofessionals/browso-standalone/releases/tag/v1.3.0  
**Website:** https://charteredprofessionals.github.io/browso-standalone/

### Added
- **Safari / macOS Sequoia Default UI Style:** Set `Safari` (`ui_style = 2`) as the default alongside `Minimal` and `Classic`. Redesigned **Settings → Appearance** with top `Color mode` + `UI style` grouped card, 12 circular accent dots inside an inset card, grouped `Wallpaper` card, and rounded-square sidebar icon badges.
- **Upgraded Settings (14 Sections, 4 Groups):** Added dedicated **Translation**, **Media Player**, **EPUB Reader**, and **Notes** sections plus upgraded **Downloads** (IDM `1–16` parallel connections, `dl:` auto-open, auto-play completed media, Media Grabber toggle). All new `Settings` fields use `#[serde(default)]` with backward-compatibility tests.
- **Whole-Site Auto-Translate:** Persistent default target language across 22 languages; translates main pages, subpages, and dynamic SPA updates automatically, silently skips pages whose `<html lang>` already matches, and adds **Always translate** / **Never translate** domain lists (with subdomain matching) in both Settings and the toolbar Translate menu.
- **Pure-Rust EPUB 2.0/3.0 Reader (`browso://epub`):** Zero-HTML native Canvas bookshelf and paginated reader with cover art extraction, Apple Books two-page spread, Serif/Sans/Mono typography, Unicode/Devanagari shaping, TOC, bookmarks, progress persistence, and full-text search.
- **Browso Notes (`browso://notes`):** Hybrid native Canvas shelf (~1 MB RAM idle) + trimmed English/OS-emoji workspace (`assets/notes.zip`, down from 5.7 MB raw) with live 5-theme sync, silent auto-save (`● Saved`), 9 database views, formulas, Mermaid, LaTeX, built-in page templates, `My templates` (`Weekly meeting notes`), and `/templates` slash command.
- **Media Grabber & Player Enhancements:** RFC 8216 `AES-128` HLS decryption via Windows CNG (DRM still strictly rejected), pure-Rust non-DRM MPEG-DASH (`.mpd`) downloader & fMP4 muxer, accurate `MP4`/`HLS`/`DASH` badge pill, and unified query params (`volume`, `speed`, `fit`, `loop`, `autoplay`).
- **3-Page Public Website (`website/`):** Live GitHub Pages site (`index.html`, `guide.html`, `privacy.html`) featuring real `1440×860` v1.3.0 screenshots, whole-site live theming (`site.css` + `theme.js`), 4 interactive feature demos, plain-English feature grid, and "Before you install" FAQ.

### Changed & Improved
- **Latency & Workerization:** Replaced per-request translation threads with a bounded 4-worker FIFO pool (`browso-tr-0..3`, queue cap `64`) and moved JSON writes onto a coalescing background `browso-persist` worker flushed cleanly on exit.
- **Branding & Copy:** Renamed `Ember tab` / `Ember tabs` to **`Ephemeral tab` / `Ephemeral tabs`** across English UI strings and docs; updated default download directory to `Browso Downloads`; fixed `update.rs::SETUP` from `Madify-Setup.exe` to `Browso-Setup.exe`.
- **Workspace & Bundle Size:** Removed dead `assets/epub/index.html`, `assets/player.html`, `browso-workspace.zip`, `offidia.html`, and `legacy-v1/target/` (**~808 MB** freed); deduplicated embedded assets in `setup/build.rs` and `build.ps1` (**−41%** `Browso-Setup.exe`, **−44%** `Browso-Portable.zip`).
- **Strict Clippy & CI:** Resolved all 41 Clippy lints across 12 Rust files and enforced strict `cargo clippy --workspace --all-targets -- -D warnings` on GitHub Actions; fixed `SHA256SUMS.txt` verification parsing in `.github/workflows/ci.yml`; verified **95/95** unit tests + **5/5** OAuth Worker tests.

### Fixed
- `ui.rs` `UI_STYLE` handler now calls `self.sync()` immediately so the native Win32 `Edit` box repositions into/out of the Safari capsule on the same click.
- `dl.rs::dl_poll()` properly clears finished IDM jobs and ignores canceled-download failure toasts.
- `engine.rs` registers `*.mpd*` in `AddWebResourceRequestedFilter` so live DASH streams are grabbed.
- `browso-notes.js` caches HTML and uses a stable `virtualMtime` so auto-save settles cleanly on **`● Saved`**.
