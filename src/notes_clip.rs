//! Safe HTML/JSON web & EPUB highlight clipper for Browso Notes (`offidia/notes` v1).
//!
//! Appends quote callouts with XSS-safe HTML escaping and source citations to the
//! home page (or first page) of an existing `offidia/notes` JSON document without
//! disturbing existing blocks, databases, templates, assets, or format identifiers.

use serde_json::{json, Value};

/// Payload representing a highlighted snippet to append to a Browso Notes notebook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipPayload {
    pub text: String,
    pub source_title: String,
    pub source_url: String,
    /// Origin label, typically `"Web"` or `"EPUB"`.
    pub kind: &'static str,
}

/// Escapes HTML special characters (`&`, `<`, `>`, `"`, `'`) to prevent XSS when
/// rendering clipped text, titles, or URLs inside `offidia/notes` HTML blocks.
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Generates a deterministic, ASCII-safe block ID for a clipped callout block.
pub fn clip_block_id(now_secs: u64, seq: usize) -> String {
    format!("b-clip-{now_secs}-{seq}")
}

/// Extracts up to 14 ASCII digits from an ISO-8601 timestamp (e.g. `2026-12-31T20:17:35Z`
/// -> `20261231201735`) for stable, collision-resistant block IDs.
fn iso_timestamp_key(now_iso: &str) -> u64 {
    let mut key: u64 = 0;
    let mut digits = 0usize;
    for b in now_iso.bytes() {
        if b.is_ascii_digit() {
            key = key.saturating_mul(10).saturating_add(u64::from(b - b'0'));
            digits += 1;
            if digits == 14 {
                break;
            }
        }
    }
    key
}

fn is_http_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn format_quote_html(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    escape_html(&normalized).replace('\n', "<br>")
}

fn format_citation_html(clip: &ClipPayload) -> String {
    let kind = clip.kind.trim();
    let title = clip.source_title.trim();
    let url = clip.source_url.trim();
    let is_epub = kind.eq_ignore_ascii_case("epub");

    let source = if !is_epub && is_http_url(url) {
        let label = if title.is_empty() { url } else { title };
        format!(
            "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>",
            escape_html(url),
            escape_html(label)
        )
    } else if !title.is_empty() && !url.is_empty() && title != url {
        format!("{} — {}", escape_html(title), escape_html(url))
    } else if !title.is_empty() {
        escape_html(title)
    } else if !url.is_empty() {
        escape_html(url)
    } else {
        String::new()
    };

    match (kind.is_empty(), source.is_empty()) {
        (false, false) => format!("{} · {}", escape_html(kind), source),
        (true, false) => source,
        (false, true) => escape_html(kind),
        (true, true) => "Saved clip".to_string(),
    }
}

fn callout_icon(kind: &str) -> &'static str {
    if kind.eq_ignore_ascii_case("epub") {
        "📖"
    } else if kind.eq_ignore_ascii_case("web") {
        "🌐"
    } else {
        "📎"
    }
}

fn unique_clip_id(blocks: &[Value], now_iso: &str) -> String {
    let stamp = iso_timestamp_key(now_iso);
    let mut seq = blocks.len().saturating_add(1);
    loop {
        let candidate = clip_block_id(stamp, seq);
        let exists = blocks
            .iter()
            .any(|b| b.get("id").and_then(Value::as_str) == Some(candidate.as_str()));
        if !exists {
            return candidate;
        }
        seq = seq.saturating_add(1);
    }
}

/// Appends a highlighted clip as a styled `callout` block to the home page
/// (or first page if `home` is absent/unmatched) of an `offidia/notes` JSON document.
///
/// Updates both the target page's `updated` timestamp and the root document's
/// `modified` timestamp to `now_iso`. Returns an error if the JSON is invalid,
/// encrypted, uses an unsupported format, or contains empty clip text.
pub fn append_clip_to_doc_json(
    doc_json: &str,
    clip: &ClipPayload,
    now_iso: &str,
) -> Result<String, &'static str> {
    let trimmed_text = clip.text.trim();
    if trimmed_text.is_empty() {
        return Err("Clip text is empty");
    }

    let mut doc: Value = serde_json::from_str(doc_json).map_err(|_| "Invalid notebook JSON")?;
    let root = doc
        .as_object_mut()
        .ok_or("Notebook JSON root must be an object")?;

    match root.get("format").and_then(Value::as_str) {
        Some("offidia/notes") => {}
        Some("offidia/encrypted") => return Err("Cannot clip into an encrypted notebook"),
        _ => return Err("Unsupported notebook format"),
    }

    let home_id = root.get("home").and_then(Value::as_str).map(str::to_owned);
    let pages = root
        .get_mut("pages")
        .and_then(Value::as_array_mut)
        .ok_or("Notebook is missing pages array")?;
    if pages.is_empty() {
        return Err("Notebook contains no pages");
    }

    let target_idx = home_id
        .as_deref()
        .and_then(|id| {
            pages
                .iter()
                .position(|p| p.get("id").and_then(Value::as_str) == Some(id))
        })
        .unwrap_or(0);

    let page = pages[target_idx]
        .as_object_mut()
        .ok_or("Target notebook page is not an object")?;

    if !page.contains_key("blocks") {
        page.insert("blocks".to_string(), json!([]));
    }
    let blocks = page
        .get_mut("blocks")
        .and_then(Value::as_array_mut)
        .ok_or("Target page blocks field is not an array")?;

    let id = unique_clip_id(blocks, now_iso);
    let html = format!(
        "“{}”<br><small>— {}</small>",
        format_quote_html(trimmed_text),
        format_citation_html(clip)
    );
    blocks.push(json!({
        "id": id,
        "type": "callout",
        "icon": callout_icon(clip.kind),
        "color": "blue_bg",
        "html": html,
    }));

    page.insert("updated".to_string(), Value::String(now_iso.to_string()));
    root.insert("modified".to_string(), Value::String(now_iso.to_string()));

    serde_json::to_string_pretty(&doc).map_err(|_| "Failed to serialize updated notebook JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_starter_json() -> String {
        json!({
            "format": "offidia/notes",
            "version": 1,
            "docId": "nb-test-1",
            "title": "Research Notes",
            "icon": "📒",
            "home": "p-home",
            "modified": "2026-12-31T00:00:00.000Z",
            "pages": [
                {
                    "id": "p-other",
                    "title": "Archive",
                    "parent": Value::Null,
                    "created": "2026-12-31T00:00:00.000Z",
                    "updated": "2026-12-31T00:00:00.000Z",
                    "blocks": [{ "id": "b-arch-1", "type": "p", "html": "Kept intact" }]
                },
                {
                    "id": "p-home",
                    "title": "Welcome to Browso Notes",
                    "parent": Value::Null,
                    "created": "2026-12-31T00:00:00.000Z",
                    "updated": "2026-12-31T00:00:00.000Z",
                    "blocks": [{ "id": "b-w1", "type": "p", "html": "<b>Existing block</b>" }]
                }
            ],
            "templates": [{ "id": "tpl-1", "name": "Weekly" }],
            "assets": { "a-1": "data:image/png;base64,AA==" }
        })
        .to_string()
    }

    #[test]
    fn escape_html_neutralizes_xss_chars() {
        let raw = r#"<script>alert("x" & 'y')</script>"#;
        assert_eq!(
            escape_html(raw),
            "&lt;script&gt;alert(&quot;x&quot; &amp; &#39;y&#39;)&lt;/script&gt;"
        );
    }

    #[test]
    fn clip_block_id_is_deterministic_and_safe() {
        assert_eq!(clip_block_id(1_767_212_255, 3), "b-clip-1767212255-3");
    }

    #[test]
    fn appends_web_clip_with_link_and_preserves_doc() {
        let now = "2026-12-31T20:17:35.000Z";
        let clip = ClipPayload {
            text: "Local-first <fast> & private.\nSecond line.".to_string(),
            source_title: r#"Browso "Docs" <v1>"#.to_string(),
            source_url: "https://example.com/post?a=1&b=2".to_string(),
            kind: "Web",
        };
        let out = append_clip_to_doc_json(&sample_starter_json(), &clip, now).unwrap();
        let doc: Value = serde_json::from_str(&out).unwrap();

        assert_eq!(doc["format"], "offidia/notes");
        assert_eq!(doc["docId"], "nb-test-1");
        assert_eq!(doc["modified"], now);
        assert_eq!(doc["templates"][0]["id"], "tpl-1");
        assert_eq!(doc["assets"]["a-1"], "data:image/png;base64,AA==");

        // Non-home page untouched
        assert_eq!(doc["pages"][0]["blocks"].as_array().unwrap().len(), 1);
        assert_eq!(doc["pages"][0]["updated"], "2026-12-31T00:00:00.000Z");

        // Home page keeps existing block and appends escaped callout
        let home = &doc["pages"][1];
        assert_eq!(home["updated"], now);
        let blocks = home["blocks"].as_array().unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0]["id"], "b-w1");
        assert_eq!(blocks[0]["html"], "<b>Existing block</b>");

        let added = &blocks[1];
        assert_eq!(added["id"], "b-clip-20261231201735-2");
        assert_eq!(added["type"], "callout");
        assert_eq!(added["icon"], "🌐");
        assert_eq!(added["color"], "blue_bg");
        let html = added["html"].as_str().unwrap();
        assert!(html.contains("Local-first &lt;fast&gt; &amp; private.<br>Second line."));
        assert!(html.contains(
            r#"<a href="https://example.com/post?a=1&amp;b=2" target="_blank" rel="noopener noreferrer">Browso &quot;Docs&quot; &lt;v1&gt;</a>"#
        ));
    }

    #[test]
    fn appends_epub_clip_as_chapter_citation_and_blocks_js_urls() {
        let now = "2026-12-31T21:00:00.000Z";
        let epub_clip = ClipPayload {
            text: "Call me Ishmael.".to_string(),
            source_title: "Moby-Dick".to_string(),
            source_url: "Chapter 1: Loomings".to_string(),
            kind: "EPUB",
        };
        let out = append_clip_to_doc_json(&sample_starter_json(), &epub_clip, now).unwrap();
        let doc: Value = serde_json::from_str(&out).unwrap();
        let html = doc["pages"][1]["blocks"][1]["html"].as_str().unwrap();
        assert_eq!(doc["pages"][1]["blocks"][1]["icon"], "📖");
        assert!(html.contains("EPUB · Moby-Dick — Chapter 1: Loomings"));
        assert!(!html.contains("<a "));

        // Reject javascript: scheme links in Web clips
        let js_clip = ClipPayload {
            text: "Test quote".to_string(),
            source_title: "Bad link".to_string(),
            source_url: "javascript:alert(1)".to_string(),
            kind: "Web",
        };
        let out2 = append_clip_to_doc_json(&sample_starter_json(), &js_clip, now).unwrap();
        let doc2: Value = serde_json::from_str(&out2).unwrap();
        let html2 = doc2["pages"][1]["blocks"][1]["html"].as_str().unwrap();
        assert!(!html2.contains("<a "));
        assert!(html2.contains("Web · Bad link — javascript:alert(1)"));
    }

    #[test]
    fn handles_missing_blocks_array_and_falls_back_to_first_page() {
        let doc_json = json!({
            "format": "offidia/notes",
            "version": 1,
            "home": "p-missing",
            "pages": [{ "id": "p-first", "title": "First" }]
        })
        .to_string();
        let clip = ClipPayload {
            text: "Note".to_string(),
            source_title: String::new(),
            source_url: "https://browso.app".to_string(),
            kind: "Web",
        };
        let out = append_clip_to_doc_json(&doc_json, &clip, "2026-12-31T22:00:00Z").unwrap();
        let doc: Value = serde_json::from_str(&out).unwrap();
        let blocks = doc["pages"][0]["blocks"].as_array().unwrap();
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0]["html"]
            .as_str()
            .unwrap()
            .contains(r#"<a href="https://browso.app""#));
    }

    #[test]
    fn rejects_invalid_encrypted_unsupported_and_empty_inputs() {
        let clip = ClipPayload {
            text: "Quote".to_string(),
            source_title: "Title".to_string(),
            source_url: "https://example.com".to_string(),
            kind: "Web",
        };
        assert_eq!(
            append_clip_to_doc_json("{not json", &clip, "2026-12-31T00:00:00Z"),
            Err("Invalid notebook JSON")
        );
        let encrypted = json!({ "format": "offidia/encrypted", "data": "..." }).to_string();
        assert_eq!(
            append_clip_to_doc_json(&encrypted, &clip, "2026-12-31T00:00:00Z"),
            Err("Cannot clip into an encrypted notebook")
        );
        let unknown = json!({ "format": "other/doc", "pages": [] }).to_string();
        assert_eq!(
            append_clip_to_doc_json(&unknown, &clip, "2026-12-31T00:00:00Z"),
            Err("Unsupported notebook format")
        );
        let empty = ClipPayload {
            text: "   \n  ".to_string(),
            ..clip
        };
        assert_eq!(
            append_clip_to_doc_json(&sample_starter_json(), &empty, "2026-12-31T00:00:00Z"),
            Err("Clip text is empty")
        );
    }
}
