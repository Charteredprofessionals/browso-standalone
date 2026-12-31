//! Direct-from-site favicon fetcher and local disk cache (no third-party proxy).
//! Inspired by the `v1.3.0` `icon.rs` pattern: tries `<root>/favicon.ico`, then parses
//! `<link rel="icon"|"shortcut icon"|"apple-touch-icon">` ranked by size, skipping SVGs.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use browso_download::default_http_client;
use browso_runtime::pool::CancellationToken;

const MAX_ICON_BYTES: usize = 512 * 1024;
const MAX_HTML_BYTES: usize = 512 * 1024;
const HIT_TTL_SECS: u64 = 30 * 24 * 3600;
const MISS_TTL_SECS: u64 = 3 * 24 * 3600;

pub fn host_from_url(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("://")?;
    let host_port = rest.split(['/', '?', '#']).next()?;
    let host = host_port
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(host_port)
        .split(':')
        .next()?;
    let clean = host.trim().to_ascii_lowercase();
    if clean.is_empty() { None } else { Some(clean) }
}

pub fn favicon_cache_path(profile_dir: &Path, host: &str) -> PathBuf {
    let clean: String = host
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect();
    profile_dir.join("favicons").join(format!("{clean}.ico"))
}

pub fn is_favicon_stale(profile_dir: &Path, host: &str) -> bool {
    let path = favicon_cache_path(profile_dir, host);
    let Ok(meta) = fs::metadata(&path) else { return true };
    let ttl = if meta.len() == 0 { MISS_TTL_SECS } else { HIT_TTL_SECS };
    meta.modified()
        .ok()
        .and_then(|t| t.elapsed().ok())
        .map(|elapsed| elapsed > Duration::from_secs(ttl))
        .unwrap_or(true)
}

/// Extracts candidate favicon URLs from an HTML `<head>`, ranked with regular 32px+ icons first.
pub fn extract_favicon_links(html: &str, root: &str) -> Vec<String> {
    let mut ranked: Vec<(u32, String)> = Vec::new();
    for part in html.split('<') {
        let lower_prefix = part.get(..5).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
        if lower_prefix != "link " && lower_prefix != "link\n" && lower_prefix != "link\t" {
            continue;
        }
        let tag = part.split('>').next().unwrap_or("");
        let rel = html_attr(tag, "rel").to_ascii_lowercase();
        let href = html_attr(tag, "href").replace("&amp;", "&");
        let is_touch = rel.starts_with("apple-touch-icon");
        let is_icon = is_touch || rel.split_whitespace().any(|r| r == "icon");
        let path_part = href.split(['?', '#']).next().unwrap_or("");
        if !is_icon
            || href.is_empty()
            || path_part.to_ascii_lowercase().ends_with(".svg")
            || html_attr(tag, "type").to_ascii_lowercase().contains("svg")
        {
            continue;
        }
        let scheme = root.split(':').next().unwrap_or("https");
        let full = if href.starts_with("https://") || href.starts_with("http://") {
            href
        } else if href.starts_with("//") {
            format!("{scheme}:{href}")
        } else if href.starts_with('/') {
            format!("{root}{href}")
        } else if href.contains(':') {
            continue;
        } else {
            format!("{root}/{href}")
        };
        let size: u32 = html_attr(tag, "sizes")
            .split(['x', 'X'])
            .next()
            .and_then(|n| n.trim().parse().ok())
            .unwrap_or(if is_touch { 180 } else { 16 });
        let rank = if size >= 32 {
            size + if is_touch { 10_000 } else { 0 }
        } else {
            20_000 - size.min(31)
        };
        ranked.push((rank, full));
    }
    ranked.sort_by_key(|(r, _)| *r);
    ranked.into_iter().map(|(_, u)| u).collect()
}

fn html_attr(tag: &str, name: &str) -> String {
    let low = tag.to_ascii_lowercase();
    for (idx, _) in low.match_indices(name) {
        let boundary_ok = low[..idx].ends_with(|c: char| c.is_whitespace() || c == '"' || c == '\'');
        if !boundary_ok {
            continue;
        }
        let Some(rest) = tag[idx + name.len()..].trim_start().strip_prefix('=') else {
            continue;
        };
        let v = rest.trim_start();
        return match v.chars().next() {
            Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or("").trim().to_string(),
            _ => v.split_whitespace().next().unwrap_or("").to_string(),
        };
    }
    String::new()
}

fn fetch_bytes_capped(url: &str, max_bytes: usize) -> Option<Vec<u8>> {
    let client = default_http_client();
    let cancel = CancellationToken::new();
    let mut reader = client.fetch_range(url, 0, None, &cancel).ok()?;
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = reader.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        if out.len().saturating_add(n) > max_bytes {
            break;
        }
        out.extend_from_slice(&buf[..n]);
    }
    if out.is_empty() { None } else { Some(out) }
}

fn looks_like_image(bytes: &[u8]) -> bool {
    if bytes.len() < 16 {
        return false;
    }
    // PNG, ICO, GIF, JPEG, WebP magic headers
    bytes.starts_with(b"\x89PNG")
        || bytes.starts_with(&[0x00, 0x00, 0x01, 0x00])
        || bytes.starts_with(b"GIF8")
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || (bytes.starts_with(b"RIFF") && bytes.len() >= 12 && &bytes[8..12] == b"WEBP")
}

/// Fetches and caches a site's favicon on a background worker thread (Lane 2).
/// Returns `Some(path)` on success or cache hit.
pub fn fetch_and_cache_favicon(profile_dir: &Path, url: &str) -> Option<PathBuf> {
    let (scheme, _) = url.split_once("://")?;
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let host = host_from_url(url)?;
    let dest = favicon_cache_path(profile_dir, &host);
    if !is_favicon_stale(profile_dir, &host) {
        return (fs::metadata(&dest).map(|m| m.len()).unwrap_or(0) > 0).then_some(dest);
    }

    let root = format!("{scheme}://{host}");
    let _ = fs::create_dir_all(dest.parent()?);

    let mut found = fetch_bytes_capped(&format!("{root}/favicon.ico"), MAX_ICON_BYTES)
        .filter(|b| looks_like_image(b));

    if found.is_none() {
        if let Some(html_bytes) = fetch_bytes_capped(&format!("{root}/"), MAX_HTML_BYTES) {
            let html = String::from_utf8_lossy(&html_bytes);
            for link in extract_favicon_links(&html, &root).into_iter().take(3) {
                if let Some(img) = fetch_bytes_capped(&link, MAX_ICON_BYTES).filter(|b| looks_like_image(b)) {
                    found = Some(img);
                    break;
                }
            }
        }
    }

    match found {
        Some(bytes) => {
            let tmp = dest.with_extension("tmp");
            if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, &dest).is_ok() {
                Some(dest)
            } else {
                let _ = fs::remove_file(&tmp);
                None
            }
        }
        None => {
            if fs::metadata(&dest).map(|m| m.len()).unwrap_or(0) == 0 {
                let _ = fs::write(&dest, []);
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_and_ranks_favicon_links() {
        let html = r#"<head>
            <LINK rel="shortcut icon" href="/old.ico">
            <link rel="icon" type="image/svg+xml" href="/vec.svg">
            <link href='//cdn.example/icon96.png?v=1&amp;x=2' sizes="96x96" rel='icon'>
            <link rel="icon" sizes="32x32" href=small.png>
            <link rel="apple-touch-icon" href="https://example.org/touch.png">
            <link rel="icon" href="data:image/png;base64,AAA">
        </head>"#;
        let out = extract_favicon_links(html, "https://example.org");
        assert_eq!(
            out,
            vec![
                "https://example.org/small.png",
                "https://cdn.example/icon96.png?v=1&x=2",
                "https://example.org/touch.png",
                "https://example.org/old.ico",
            ]
        );
    }

    #[test]
    fn rejects_non_image_bytes_and_extracts_hosts() {
        assert!(!looks_like_image(b"<!doctype html><title>404</title>"));
        assert!(looks_like_image(b"\x89PNG\r\n\x1a\n0123456789abcdef"));
        assert_eq!(host_from_url("https://GitHub.com:443/repo").as_deref(), Some("github.com"));
    }
}
