//! Pure-Rust EPUB 2.0 & 3.0 parser and block model.
//! Zero HTML, zero JavaScript, zero WebView2 — parses `.epub` ZIP archives, OPF metadata,
//! cover art, EPUB3 `nav.xhtml` & EPUB2 `toc.ncx` tables of contents, and XHTML chapters
//! into structured blocks for native Win32/GDI+ rendering and word-wrap pagination.

use std::collections::HashMap;
use std::path::Path;

use crate::zip_rs::{normalize_zip_path, ZipArchive};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpubMeta {
    pub title: String,
    pub author: String,
    pub publisher: String,
    pub language: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TocItem {
    pub title: String,
    pub chapter_idx: usize,
    pub level: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading(u8, String),
    Para(String),
    Quote(String),
    ListItem(String, String),
    Rule,
}

#[derive(Clone, Debug)]
pub struct Chapter {
    pub title: String,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug)]
pub struct SearchHit {
    pub chapter_idx: usize,
    pub chapter_title: String,
    pub snippet: String,
}

pub struct EpubBook {
    pub meta: EpubMeta,
    pub cover_bytes: Option<Vec<u8>>,
    pub toc: Vec<TocItem>,
    pub chapters: Vec<Chapter>,
}

impl EpubBook {
    pub fn open_path(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("Could not read EPUB file: {e}"))?;
        Self::open_bytes(bytes, path.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled Book"))
    }

    pub fn open_bytes(bytes: Vec<u8>, fallback_title: &str) -> Result<Self, String> {
        let zip = ZipArchive::open(bytes)?;

        // 1. Locate OPF package path from META-INF/container.xml
        let opf_path = if let Ok(container) = zip.read_string("META-INF/container.xml") {
            find_attr_in_tag(&container, "rootfile", "full-path")
                .map(|p| normalize_zip_path(&p))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let opf_path = if !opf_path.is_empty() {
            opf_path
        } else {
            zip.names()
                .iter()
                .find(|n| n.to_ascii_lowercase().ends_with(".opf"))
                .cloned()
                .ok_or_else(|| "No OPF package file found inside EPUB".to_string())?
        };
        let opf_dir = parent_dir(&opf_path);
        let opf_xml = zip.read_string(&opf_path)?;

        // 2. Parse metadata
        let meta = parse_metadata(&opf_xml, fallback_title);

        // 3. Parse manifest: id -> (resolved_href, media_type, properties)
        let mut manifest: HashMap<String, ManifestItem> = HashMap::new();
        let mut cover_id: Option<String> = None;
        let mut nav_path: Option<String> = None;
        let mut ncx_path: Option<String> = None;
        let mut cover_href_prop: Option<String> = None;

        for tag in iter_tags(&opf_xml) {
            let name = local_name(&tag.name);
            if name == "meta" && cover_id.is_none() {
                if tag.attr("name").is_some_and(|n| n.eq_ignore_ascii_case("cover")) {
                    if let Some(c) = tag.attr("content") {
                        cover_id = Some(c.to_string());
                    }
                }
            } else if name == "item" {
                let (Some(id), Some(href)) = (tag.attr("id"), tag.attr("href")) else { continue };
                let media_type = tag.attr("media-type").unwrap_or_default().to_ascii_lowercase();
                let props = tag.attr("properties").unwrap_or_default().to_ascii_lowercase();
                let resolved = resolve_href(&opf_dir, &href);
                if props.split_whitespace().any(|p| p == "nav") && nav_path.is_none() {
                    nav_path = Some(resolved.clone());
                }
                if props.split_whitespace().any(|p| p == "cover-image") && cover_href_prop.is_none() {
                    cover_href_prop = Some(resolved.clone());
                }
                if media_type == "application/x-dtbncx+xml" && ncx_path.is_none() {
                    ncx_path = Some(resolved.clone());
                }
                manifest.insert(
                    id.to_string(),
                    ManifestItem { href: resolved, media_type },
                );
            }
        }

        // 4. Locate & read cover image bytes (EPUB3 cover-image, EPUB2 meta id OR direct href,
        //    manifest heuristic, or <img>/<image> inside the first spine XHTML page).
        let cover_path = cover_href_prop
            .or_else(|| {
                cover_id.as_deref().and_then(|cid| {
                    manifest.get(cid).map(|m| m.href.clone()).or_else(|| {
                        let resolved = resolve_href(&opf_dir, cid);
                        zip.names().iter().find(|n| n.eq_ignore_ascii_case(&resolved)).cloned()
                    })
                })
            })
            .or_else(|| {
                manifest
                    .iter()
                    .find(|(id, m)| {
                        m.media_type.starts_with("image/")
                            && (id.to_ascii_lowercase().contains("cover")
                                || m.href.to_ascii_lowercase().contains("cover"))
                    })
                    .map(|(_, m)| m.href.clone())
            });

        // 5. Parse spine order
        let mut spine_ids = Vec::new();
        for tag in iter_tags(&opf_xml) {
            let name = local_name(&tag.name);
            if name == "spine" && ncx_path.is_none() {
                if let Some(toc_id) = tag.attr("toc") {
                    if let Some(m) = manifest.get(&toc_id) {
                        ncx_path = Some(m.href.clone());
                    }
                }
            } else if name == "itemref" {
                if let Some(idref) = tag.attr("idref") {
                    spine_ids.push(idref.to_string());
                }
            }
        }

        // If manifest/meta lacked a cover, inspect first spine XHTML for an embedded <img>/<image>
        let cover_path = cover_path.or_else(|| {
            let first_id = spine_ids.first()?;
            let first_item = manifest.get(first_id)?;
            let html = zip.read_string(&first_item.href).ok()?;
            let base = parent_dir(&first_item.href);
            for tag in iter_tags(&html) {
                let ln = local_name(tag.name);
                let raw_src = if ln == "img" {
                    tag.attr("src")
                } else if ln == "image" {
                    tag.attr("href").or_else(|| tag.attr("xlink:href"))
                } else {
                    None
                };
                if let Some(src) = raw_src {
                    let cand = resolve_href(&base, &src);
                    if let Some(found) = zip.names().iter().find(|n| n.eq_ignore_ascii_case(&cand)) {
                        return Some(found.clone());
                    }
                }
            }
            None
        });
        let cover_bytes = cover_path.and_then(|p| zip.read(&p).ok()).filter(|b| !b.is_empty());

        // 6. Build href -> chapter_idx lookup while reading spine XHTML chapters
        let mut chapters = Vec::new();
        let mut href_to_idx: HashMap<String, usize> = HashMap::new();
        for id in spine_ids {
            let Some(item) = manifest.get(&id) else { continue };
            let low = item.href.to_ascii_lowercase();
            if !(item.media_type.contains("html")
                || item.media_type.contains("xml")
                || low.ends_with(".xhtml")
                || low.ends_with(".html")
                || low.ends_with(".htm"))
            {
                continue;
            }
            let Ok(html) = zip.read_string(&item.href) else { continue };
            let (doc_title, blocks) = parse_chapter_html(&html);
            let idx = chapters.len();
            href_to_idx.insert(item.href.to_ascii_lowercase(), idx);
            let fallback = format!("Chapter {}", idx + 1);
            let title = if !doc_title.is_empty() {
                doc_title
            } else if let Some(h) = blocks.iter().find_map(|b| match b {
                Block::Heading(_, t) if !t.trim().is_empty() => Some(t.trim().to_string()),
                _ => None,
            }) {
                h
            } else {
                fallback
            };
            chapters.push(Chapter {
                title,
                blocks,
            });
        }

        if chapters.is_empty() {
            return Err("No readable chapters found in EPUB".into());
        }

        // 7. Parse Table of Contents (EPUB3 nav.xhtml first, fallback to EPUB2 toc.ncx)
        let mut toc = if let Some(ref np) = nav_path {
            zip.read_string(np)
                .ok()
                .map(|xml| parse_nav_toc(&xml, &parent_dir(np), &href_to_idx))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if toc.is_empty() {
            if let Some(ref ncx) = ncx_path {
                toc = zip
                    .read_string(ncx)
                    .ok()
                    .map(|xml| parse_ncx_toc(&xml, &parent_dir(ncx), &href_to_idx))
                    .unwrap_or_default();
            }
        }
        if toc.is_empty() {
            toc = chapters
                .iter()
                .enumerate()
                .map(|(i, ch)| TocItem { title: ch.title.clone(), chapter_idx: i, level: 0 })
                .collect();
        } else {
            // Backfill better chapter titles from TOC entries
            for t in &toc {
                if let Some(ch) = chapters.get_mut(t.chapter_idx) {
                    if ch.title.starts_with("Chapter ") && !t.title.is_empty() {
                        ch.title = t.title.clone();
                    }
                }
            }
        }

        Ok(Self { meta, cover_bytes, toc, chapters })
    }

    pub fn search(&self, query: &str, max_hits: usize) -> Vec<SearchHit> {
        let q = query.trim().to_ascii_lowercase();
        if q.chars().count() < 2 {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for (idx, ch) in self.chapters.iter().enumerate() {
            for b in &ch.blocks {
                let text = match b {
                    Block::Heading(_, s) | Block::Para(s) | Block::Quote(s) | Block::ListItem(_, s) => s,
                    Block::Rule => continue,
                };
                let low = text.to_ascii_lowercase();
                if let Some(pos) = low.find(&q) {
                    let start = floor_char_boundary(text, pos.saturating_sub(36));
                    let end = ceil_char_boundary(text, (pos + q.len() + 64).min(text.len()));
                    let mut snip = text[start..end].trim().to_string();
                    if start > 0 { snip.insert_str(0, "…"); }
                    if end < text.len() { snip.push('…'); }
                    hits.push(SearchHit {
                        chapter_idx: idx,
                        chapter_title: ch.title.clone(),
                        snippet: snip,
                    });
                    if hits.len() >= max_hits {
                        return hits;
                    }
                    break; // one hit per block
                }
            }
        }
        hits
    }
}

struct ManifestItem {
    href: String,
    media_type: String,
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn ceil_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

fn parent_dir(path: &str) -> String {
    match path.rsplit_once('/') {
        Some((dir, _)) => dir.to_string(),
        None => String::new(),
    }
}

fn resolve_href(base_dir: &str, href: &str) -> String {
    let bare = href.split('#').next().unwrap_or(href);
    let combined = if base_dir.is_empty() {
        bare.to_string()
    } else {
        format!("{base_dir}/{bare}")
    };
    normalize_zip_path(&combined)
}

fn local_name(tag: &str) -> String {
    let clean = tag.trim_start_matches('/').trim_end_matches('/');
    clean
        .rsplit_once(':')
        .map(|(_, r)| r)
        .unwrap_or(clean)
        .to_ascii_lowercase()
}

struct XmlTag<'a> {
    name: &'a str,
    attrs: &'a str,
    closing: bool,
}

impl<'a> XmlTag<'a> {
    fn attr(&self, key: &str) -> Option<String> {
        let mut s = self.attrs;
        let k_low = key.to_ascii_lowercase();
        while !s.is_empty() {
            s = s.trim_start();
            let eq = s.find('=')?;
            let name = s[..eq].trim().to_ascii_lowercase();
            s = s[eq + 1..].trim_start();
            let (val, rest) = if let Some(after) = s.strip_prefix('"') {
                let end = after.find('"')?;
                (&after[..end], &after[end + 1..])
            } else if let Some(after) = s.strip_prefix('\'') {
                let end = after.find('\'')?;
                (&after[..end], &after[end + 1..])
            } else {
                let end = s.find(|c: char| c.is_whitespace() || c == '/' || c == '>').unwrap_or(s.len());
                (&s[..end], &s[end..])
            };
            if name == k_low {
                return Some(decode_entities(val.trim()));
            }
            s = rest;
        }
        None
    }
}

fn iter_tags(xml: &str) -> Vec<XmlTag<'_>> {
    let mut tags = Vec::new();
    let mut i = 0;
    let bytes = xml.as_bytes();
    while let Some(rel) = xml[i..].find('<') {
        let start = i + rel;
        if xml[start..].starts_with("<!--") {
            i = xml[start + 4..].find("-->").map_or(xml.len(), |e| start + 4 + e + 3);
            continue;
        }
        if xml[start..].starts_with("<![CDATA[") {
            i = xml[start + 9..].find("]]>").map_or(xml.len(), |e| start + 9 + e + 3);
            continue;
        }
        let Some(end_rel) = xml[start..].find('>') else { break };
        let end = start + end_rel;
        let inner = xml[start + 1..end].trim();
        i = end + 1;
        if inner.is_empty() || inner.starts_with('?') || inner.starts_with('!') {
            continue;
        }
        let closing = inner.starts_with('/');
        let body = inner.trim_start_matches('/').trim_end_matches('/').trim();
        let name_end = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        let name = &body[..name_end];
        let attrs = if name_end < body.len() { &body[name_end..] } else { "" };
        if !name.is_empty() && bytes.get(start) == Some(&b'<') {
            tags.push(XmlTag { name, attrs, closing });
        }
    }
    tags
}

fn find_attr_in_tag(xml: &str, wanted_tag: &str, wanted_attr: &str) -> Option<String> {
    let w = wanted_tag.to_ascii_lowercase();
    iter_tags(xml)
        .into_iter()
        .find(|t| !t.closing && local_name(t.name) == w)
        .and_then(|t| t.attr(wanted_attr))
}

fn extract_first_tag_text(xml: &str, tag_local: &str) -> Option<String> {
    let low = xml.to_ascii_lowercase();
    let needle = format!(":{}", tag_local.to_ascii_lowercase());
    let plain = format!("<{}", tag_local.to_ascii_lowercase());
    let mut pos = 0;
    while let Some(rel) = low[pos..].find('<') {
        let start = pos + rel;
        let slice = &low[start..];
        let matches = slice.starts_with(&plain)
            && slice.as_bytes().get(plain.len()).is_some_and(|b| b.is_ascii_whitespace() || *b == b'>')
            || slice.find('>').is_some_and(|gt| {
                let head = &slice[1..gt];
                let name = head.split_whitespace().next().unwrap_or("");
                name.ends_with(&needle) && !name.starts_with('/')
            });
        if matches {
            let gt = start + xml[start..].find('>')?;
            let close_start = low[gt + 1..].find("</")? + gt + 1;
            let raw = &xml[gt + 1..close_start];
            let cleaned = strip_tags_and_decode(raw);
            if !cleaned.is_empty() {
                return Some(cleaned);
            }
        }
        pos = start + 1;
    }
    None
}

fn parse_metadata(opf: &str, fallback_title: &str) -> EpubMeta {
    EpubMeta {
        title: extract_first_tag_text(opf, "title").unwrap_or_else(|| fallback_title.to_string()),
        author: extract_first_tag_text(opf, "creator").unwrap_or_else(|| "Unknown Author".to_string()),
        publisher: extract_first_tag_text(opf, "publisher").unwrap_or_default(),
        language: extract_first_tag_text(opf, "language").unwrap_or_else(|| "en".to_string()),
        description: extract_first_tag_text(opf, "description").unwrap_or_default(),
    }
}

fn parse_nav_toc(html: &str, base_dir: &str, href_to_idx: &HashMap<String, usize>) -> Vec<TocItem> {
    let mut out = Vec::new();
    let mut in_nav = false;
    let mut i = 0;
    while let Some(rel) = html[i..].find('<') {
        let start = i + rel;
        let Some(end_rel) = html[start..].find('>') else { break };
        let end = start + end_rel;
        let raw_tag = &html[start + 1..end];
        let trimmed = raw_tag.trim();
        let closing = trimmed.starts_with('/');
        let body = trimmed.trim_start_matches('/').trim_end_matches('/').trim();
        let name_end = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        let name = local_name(&body[..name_end]);
        let attrs = if name_end < body.len() { &body[name_end..] } else { "" };

        if name == "nav" {
            if closing {
                if in_nav && !out.is_empty() {
                    break;
                }
                in_nav = false;
            } else {
                let low = attrs.to_ascii_lowercase();
                if low.contains("toc") || !in_nav {
                    in_nav = true;
                }
            }
        } else if in_nav && !closing && name == "a" {
            let tag = XmlTag { name: &body[..name_end], attrs, closing: false };
            if let Some(href) = tag.attr("href") {
                if let Some(close_a) = html[end + 1..].to_ascii_lowercase().find("</a>") {
                    let label = strip_tags_and_decode(&html[end + 1..end + 1 + close_a]);
                    let resolved = resolve_href(base_dir, &href).to_ascii_lowercase();
                    if let Some(&idx) = href_to_idx.get(&resolved) {
                        if !label.is_empty() {
                            out.push(TocItem { title: label, chapter_idx: idx, level: 0 });
                        }
                    }
                    i = end + 1 + close_a + 4;
                    continue;
                }
            }
        }
        i = end + 1;
    }
    out
}

fn parse_ncx_toc(xml: &str, base_dir: &str, href_to_idx: &HashMap<String, usize>) -> Vec<TocItem> {
    let mut out = Vec::new();
    let low = xml.to_ascii_lowercase();
    let mut pos = 0;
    let mut last_label = String::new();
    while let Some(rel) = low[pos..].find('<') {
        let start = pos + rel;
        let Some(end_rel) = xml[start..].find('>') else { break };
        let end = start + end_rel;
        let inner = xml[start + 1..end].trim();
        let closing = inner.starts_with('/');
        let body = inner.trim_start_matches('/').trim_end_matches('/').trim();
        let name_end = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        let name = local_name(&body[..name_end]);
        let attrs = if name_end < body.len() { &body[name_end..] } else { "" };

        if !closing && name == "text" {
            if let Some(cl) = low[end + 1..].find("</") {
                last_label = strip_tags_and_decode(&xml[end + 1..end + 1 + cl]);
                pos = end + 1 + cl;
                continue;
            }
        } else if !closing && name == "content" {
            let tag = XmlTag { name: &body[..name_end], attrs, closing: false };
            if let Some(src) = tag.attr("src") {
                let resolved = resolve_href(base_dir, &src).to_ascii_lowercase();
                if let Some(&idx) = href_to_idx.get(&resolved) {
                    let title = if last_label.is_empty() {
                        format!("Chapter {}", idx + 1)
                    } else {
                        std::mem::take(&mut last_label)
                    };
                    out.push(TocItem { title, chapter_idx: idx, level: 0 });
                }
            }
        }
        pos = end + 1;
    }
    out
}

fn parse_chapter_html(html: &str) -> (String, Vec<Block>) {
    let title = extract_first_tag_text(html, "title").unwrap_or_default();
    let low = html.to_ascii_lowercase();
    let body_start = low
        .find("<body")
        .and_then(|p| low[p..].find('>').map(|gt| p + gt + 1))
        .unwrap_or(0);
    let body_end = low[body_start..].rfind("</body>").map_or(html.len(), |e| body_start + e);
    let body = &html[body_start..body_end];

    let mut blocks = Vec::new();
    let mut current = String::new();
    let mut mode: BlockMode = BlockMode::Para;
    let mut skip_depth = 0usize;
    let mut i = 0;

    let flush = |mode: BlockMode, cur: &mut String, blocks: &mut Vec<Block>| {
        let cleaned = collapse_ws(cur);
        cur.clear();
        if cleaned.is_empty() {
            return;
        }
        match mode {
            BlockMode::Heading(l) => blocks.push(Block::Heading(l, cleaned)),
            BlockMode::Quote => blocks.push(Block::Quote(cleaned)),
            BlockMode::ListItem => blocks.push(Block::ListItem("•".into(), cleaned)),
            BlockMode::Para => blocks.push(Block::Para(cleaned)),
        }
    };

    while i < body.len() {
        if let Some(rel) = body[i..].find('<') {
            if rel > 0 && skip_depth == 0 {
                current.push_str(&decode_entities(&body[i..i + rel]));
            }
            let start = i + rel;
            if body[start..].starts_with("<!--") {
                i = body[start + 4..].find("-->").map_or(body.len(), |e| start + 4 + e + 3);
                continue;
            }
            let Some(end_rel) = body[start..].find('>') else { break };
            let end = start + end_rel;
            let inner = body[start + 1..end].trim();
            i = end + 1;
            if inner.is_empty() || inner.starts_with('?') || inner.starts_with('!') {
                continue;
            }
            let closing = inner.starts_with('/');
            let self_close = inner.ends_with('/');
            let t = inner.trim_start_matches('/').trim_end_matches('/').trim();
            let name_end = t.find(|c: char| c.is_whitespace()).unwrap_or(t.len());
            let name = local_name(&t[..name_end]);

            if matches!(name.as_str(), "script" | "style" | "head" | "svg" | "title") {
                if !self_close {
                    if closing {
                        skip_depth = skip_depth.saturating_sub(1);
                    } else {
                        skip_depth += 1;
                    }
                }
                continue;
            }
            if skip_depth > 0 {
                continue;
            }

            match name.as_str() {
                "h1" => {
                    flush(mode, &mut current, &mut blocks);
                    mode = if closing { BlockMode::Para } else { BlockMode::Heading(1) };
                }
                "h2" => {
                    flush(mode, &mut current, &mut blocks);
                    mode = if closing { BlockMode::Para } else { BlockMode::Heading(2) };
                }
                "h3" | "h4" | "h5" | "h6" => {
                    flush(mode, &mut current, &mut blocks);
                    mode = if closing { BlockMode::Para } else { BlockMode::Heading(3) };
                }
                "p" | "div" | "section" | "article" | "header" | "footer" => {
                    flush(mode, &mut current, &mut blocks);
                    mode = BlockMode::Para;
                }
                "blockquote" => {
                    flush(mode, &mut current, &mut blocks);
                    mode = if closing { BlockMode::Para } else { BlockMode::Quote };
                }
                "li" => {
                    flush(mode, &mut current, &mut blocks);
                    mode = if closing { BlockMode::Para } else { BlockMode::ListItem };
                }
                "br" => {
                    if !current.ends_with('\n') && !current.is_empty() {
                        current.push('\n');
                    }
                }
                "hr" => {
                    flush(mode, &mut current, &mut blocks);
                    blocks.push(Block::Rule);
                    mode = BlockMode::Para;
                }
                _ => {}
            }
        } else {
            if skip_depth == 0 {
                current.push_str(&decode_entities(&body[i..]));
            }
            break;
        }
    }
    flush(mode, &mut current, &mut blocks);
    (title, blocks)
}

#[derive(Clone, Copy)]
enum BlockMode {
    Heading(u8),
    Para,
    Quote,
    ListItem,
}

fn strip_tags_and_decode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    collapse_ws(&decode_entities(&out))
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for line in s.split('\n') {
        if !out.is_empty() {
            out.push('\n');
        }
        prev_space = false;
        let trimmed = line.trim();
        for ch in trimmed.chars() {
            if ch.is_whitespace() || ch == '\u{00a0}' {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            } else {
                out.push(ch);
                prev_space = false;
            }
        }
    }
    let _ = prev_space;
    out.trim().to_string()
}

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(rel) = s[i..].find('&') {
        let start = i + rel;
        out.push_str(&s[i..start]);
        if let Some(semi_rel) = s[start..].find(';') {
            if semi_rel <= 12 {
                let ent = &s[start + 1..start + semi_rel];
                let decoded = match ent {
                    "amp" => Some("&".to_string()),
                    "lt" => Some("<".to_string()),
                    "gt" => Some(">".to_string()),
                    "quot" => Some("\"".to_string()),
                    "apos" => Some("'".to_string()),
                    "nbsp" => Some(" ".to_string()),
                    "mdash" => Some("—".to_string()),
                    "ndash" => Some("–".to_string()),
                    "hellip" => Some("…".to_string()),
                    "lsquo" => Some("‘".to_string()),
                    "rsquo" => Some("’".to_string()),
                    "ldquo" => Some("“".to_string()),
                    "rdquo" => Some("”".to_string()),
                    "copy" => Some("©".to_string()),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                        u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32).map(|c| c.to_string())
                    }
                    _ if ent.starts_with('#') => {
                        ent[1..].parse::<u32>().ok().and_then(char::from_u32).map(|c| c.to_string())
                    }
                    _ => None,
                };
                if let Some(d) = decoded {
                    out.push_str(&d);
                    i = start + semi_rel + 1;
                    continue;
                }
            }
        }
        out.push('&');
        i = start + 1;
    }
    out.push_str(&s[i..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip_rs::build_stored_zip;

    #[test]
    fn parses_complete_epub_metadata_toc_chapters_and_search() {
        let container = br#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;

        let opf = br#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Dune &amp; Beyond</dc:title>
    <dc:creator>Frank Herbert</dc:creator>
    <dc:language>en</dc:language>
    <meta name="cover" content="cov"/>
  </metadata>
  <manifest>
    <item id="cov" href="images/cover.png" media-type="image/png" properties="cover-image"/>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch2" href="text/ch2.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
    <itemref idref="ch2"/>
  </spine>
</package>"#;

        let nav = br#"<html><body><nav epub:type="toc"><ol>
  <li><a href="text/ch1.xhtml">Book One: Arrakis</a></li>
  <li><a href="text/ch2.xhtml">Book Two: Muad&rsquo;Dib</a></li>
</ol></nav></body></html>"#;

        let ch1 = br#"<html><head><title>Ch1</title></head><body>
  <h1>Arrival on Arrakis</h1>
  <p>A beginning is the time for taking the most delicate care &mdash; Paul Atreides watched the desert.</p>
  <blockquote>Fear is the mind-killer.</blockquote>
</body></html>"#;

        let ch2 = br#"<html><body><h2>The Desert Power</h2><p>The spice must flow across the cosmos.</p></body></html>"#;

        let raw = build_stored_zip(&[
            ("META-INF/container.xml", container),
            ("OEBPS/content.opf", opf),
            ("OEBPS/images/cover.png", b"\x89PNGfake"),
            ("OEBPS/nav.xhtml", nav),
            ("OEBPS/text/ch1.xhtml", ch1),
            ("OEBPS/text/ch2.xhtml", ch2),
        ]);

        let book = EpubBook::open_bytes(raw, "Fallback").unwrap();
        assert_eq!(book.meta.title, "Dune & Beyond");
        assert_eq!(book.meta.author, "Frank Herbert");
        assert_eq!(book.cover_bytes.as_deref(), Some(b"\x89PNGfake".as_slice()));
        assert_eq!(book.chapters.len(), 2);
        assert_eq!(book.toc.len(), 2);
        assert_eq!(book.toc[0].title, "Book One: Arrakis");
        assert_eq!(book.toc[1].title, "Book Two: Muad’Dib");
        assert!(matches!(&book.chapters[0].blocks[0], Block::Heading(1, s) if s == "Arrival on Arrakis"));
        assert!(matches!(&book.chapters[0].blocks[1], Block::Para(s) if s.contains("—")));
        assert!(matches!(&book.chapters[0].blocks[2], Block::Quote(s) if s == "Fear is the mind-killer."));

        let hits = book.search("spice", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].chapter_idx, 1);
    }

    #[test]
    fn extracts_cover_from_first_spine_img_and_preserves_long_text() {
        let container = br#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#;
        let opf = br#"<package version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
            <dc:title>Cover Test</dc:title><dc:creator>Author Name</dc:creator>
        </metadata><manifest>
            <item id="covpage" href="text/cover.xhtml" media-type="application/xhtml+xml"/>
            <item id="art" href="images/art.png" media-type="image/png"/>
            <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
        </manifest><spine><itemref idref="covpage"/><itemref idref="ch1"/></spine></package>"#;
        let cov_xhtml = br#"<html><body><div><img src="../images/art.png" alt="Cover"/></div></body></html>"#;
        let long_body = "Long sentence with <em>emphasis</em> and <strong>weight</strong>. ".repeat(180);
        let ch1 = format!("<html><body><p>{long_body}</p></body></html>");

        let raw = build_stored_zip(&[
            ("META-INF/container.xml", container),
            ("OEBPS/content.opf", opf),
            ("OEBPS/text/cover.xhtml", cov_xhtml),
            ("OEBPS/images/art.png", b"\x89PNGart"),
            ("OEBPS/text/ch1.xhtml", ch1.as_bytes()),
        ]);

        let book = EpubBook::open_bytes(raw, "Fallback").unwrap();
        assert_eq!(book.cover_bytes.as_deref(), Some(b"\x89PNGart".as_slice()));
        assert_eq!(book.chapters.len(), 2);
        match &book.chapters[1].blocks[0] {
            Block::Para(s) => assert_eq!(s.len(), 7199, "exact paragraph length mismatch"),
            other => panic!("expected Para, got {other:?}"),
        }
    }
}
