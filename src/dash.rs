//! Non-DRM MPEG-DASH (`.mpd`) manifest parser and VOD downloader.
//! Reuses `media`'s WinHTTP `Source`, security guards (YouTube `refused`, no userinfo `@`, no HTTPS->HTTP downgrade,
//! origin-scoped cookies), and `mux_fmp4` container muxer. Any representation carrying `<ContentProtection>` is
//! strictly treated as DRM/encrypted and never downloaded.
use crate::media::{
    disk, fetch, fetch_bytes, mux_fmp4, quality_rank, resolution_label, resolve_url, Fallible, Job,
    MediaItem, Segment, Source, FAILED, LIVE, LOCKED, MAX_PLAYLIST_BYTES, REFUSED, SEPARATE,
};
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;

/// Parsed non-DRM DASH track candidate.
#[derive(Clone, Debug)]
pub struct DashRep {
    pub id: String,
    pub bandwidth: u64,
    pub quality: String,
    pub is_mp4: bool,
    pub segments: Vec<Segment>,
    pub single_url: Option<String>,
}

/// Parsed VOD MPEG-DASH manifest.
#[derive(Clone, Debug, Default)]
pub struct DashManifest {
    pub live: bool,
    pub drm_only: bool,
    pub duration: f64,
    pub videos: Vec<DashRep>,
    pub audios: Vec<DashRep>,
}

// --- Minimal Pure-Rust XML DOM (zero external crates) ---

#[derive(Clone, Debug, Default)]
struct XmlNode {
    tag: String,
    attrs: Vec<(String, String)>,
    text: String,
    children: Vec<XmlNode>,
}

impl XmlNode {
    fn local_name(&self) -> &str {
        self.tag.rsplit(':').next().unwrap_or(&self.tag)
    }
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    fn child(&self, local: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.local_name().eq_ignore_ascii_case(local))
    }
    fn children<'a>(&'a self, local: &'a str) -> impl Iterator<Item = &'a XmlNode> {
        self.children.iter().filter(move |c| c.local_name().eq_ignore_ascii_case(local))
    }
    fn child_text(&self, local: &str) -> Option<&str> {
        self.child(local).map(|c| c.text.trim()).filter(|t| !t.is_empty())
    }
}

fn unescape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let ent = &after[..semi];
            let ch = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                e if e.starts_with("#x") || e.starts_with("#X") => {
                    u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32)
                }
                e if e.starts_with('#') => e[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(c) = ch {
                out.push(c);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn parse_attrs(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let b = raw.as_bytes();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let ks = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'/' {
            i += 1;
        }
        if i == ks {
            i += 1;
            continue;
        }
        let key = raw[ks..i].to_string();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            continue;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let q = b[i];
        if q == b'"' || q == b'\'' {
            i += 1;
            let vs = i;
            while i < b.len() && b[i] != q {
                i += 1;
            }
            out.push((key, unescape_xml(&raw[vs..i])));
            if i < b.len() {
                i += 1;
            }
        } else {
            let vs = i;
            while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                i += 1;
            }
            out.push((key, unescape_xml(&raw[vs..i])));
        }
    }
    out
}

fn parse_xml(xml: &str) -> Option<XmlNode> {
    let mut stack: Vec<XmlNode> = Vec::new();
    let mut root: Option<XmlNode> = None;
    let s = xml.trim_start_matches('\u{feff}');
    let mut pos = 0;
    while pos < s.len() {
        let rest = &s[pos..];
        let Some(lt) = rest.find('<') else {
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&unescape_xml(rest));
            }
            break;
        };
        if lt > 0 {
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&unescape_xml(&rest[..lt]));
            }
        }
        let tag_start = &rest[lt..];
        if tag_start.starts_with("<!--") {
            let end = tag_start.find("-->")? + 3;
            pos += lt + end;
            continue;
        }
        if tag_start.starts_with("<?") {
            let end = tag_start.find("?>")? + 2;
            pos += lt + end;
            continue;
        }
        if tag_start.starts_with("<![CDATA[") {
            let end = tag_start.find("]]>")?;
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&tag_start[9..end]);
            }
            pos += lt + end + 3;
            continue;
        }
        if tag_start.starts_with("<!") {
            let end = tag_start.find('>')? + 1;
            pos += lt + end;
            continue;
        }
        // Locate closing '>' outside quoted attribute values.
        let tb = tag_start.as_bytes();
        let mut i = 1;
        let mut quote = 0u8;
        while i < tb.len() {
            let ch = tb[i];
            if quote != 0 {
                if ch == quote {
                    quote = 0;
                }
            } else if ch == b'"' || ch == b'\'' {
                quote = ch;
            } else if ch == b'>' {
                break;
            }
            i += 1;
        }
        if i >= tb.len() {
            return root;
        }
        let inner = &tag_start[1..i];
        pos += lt + i + 1;
        if let Some(close) = inner.strip_prefix('/') {
            let name = close.trim();
            if let Some(node) = stack.pop() {
                if node.tag.eq_ignore_ascii_case(name) {
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(node);
                    } else {
                        root = Some(node);
                    }
                } else {
                    // Mismatched close tag: push back safely and keep going.
                    stack.push(node);
                }
            }
        } else {
            let (body, self_close) = match inner.trim_end().strip_suffix('/') {
                Some(b) => (b, true),
                None => (inner, false),
            };
            let split = body.find(|c: char| c.is_ascii_whitespace()).unwrap_or(body.len());
            let tag = body[..split].trim().to_string();
            if tag.is_empty() {
                continue;
            }
            let attrs = parse_attrs(&body[split..]);
            let node = XmlNode { tag, attrs, text: String::new(), children: Vec::new() };
            if self_close {
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                } else {
                    root = Some(node);
                }
            } else {
                stack.push(node);
            }
        }
    }
    root.or_else(|| stack.pop())
}

// --- ISO 8601 duration & byte-range helpers ---

/// Parses ISO 8601 durations such as `PT1H2M3.45S`, `P0DT5M`, or `PT90S`.
pub fn parse_iso_duration(s: &str) -> f64 {
    let s = s.trim();
    let Some(rest) = s.strip_prefix('P').or_else(|| s.strip_prefix('p')) else { return 0.0 };
    let mut total = 0.0;
    let mut in_time = false;
    let mut num = String::new();
    for ch in rest.chars() {
        match ch {
            'T' | 't' => in_time = true,
            '0'..='9' | '.' => num.push(ch),
            'D' | 'd' if !in_time => {
                total += num.parse::<f64>().unwrap_or(0.0) * 86_400.0;
                num.clear();
            }
            'H' | 'h' if in_time => {
                total += num.parse::<f64>().unwrap_or(0.0) * 3_600.0;
                num.clear();
            }
            'M' | 'm' if in_time => {
                total += num.parse::<f64>().unwrap_or(0.0) * 60.0;
                num.clear();
            }
            'S' | 's' if in_time => {
                total += num.parse::<f64>().unwrap_or(0.0);
                num.clear();
            }
            _ => num.clear(),
        }
    }
    if total.is_finite() && total > 0.0 { total } else { 0.0 }
}

/// Parses DASH inclusive byte range `start-end` into exclusive `(start, end + 1)`.
fn parse_dash_range(s: &str) -> Option<(i64, i64)> {
    let (a, b) = s.trim().split_once('-')?;
    let start = a.trim().parse::<i64>().ok().filter(|v| *v >= 0)?;
    let end_inc = b.trim().parse::<i64>().ok().filter(|v| *v >= start)?;
    Some((start, end_inc.checked_add(1)?))
}

/// Substitutes `$RepresentationID$`, `$Bandwidth$`, `$Time$`, `$Number$`, and `$Number%0Nd$`.
fn expand_template(tpl: &str, rep_id: &str, bw: u64, number: u64, time: u64) -> String {
    let mut out = String::with_capacity(tpl.len() + 16);
    let mut rest = tpl;
    while let Some(dollar) = rest.find('$') {
        out.push_str(&rest[..dollar]);
        let after = &rest[dollar + 1..];
        let Some(end) = after.find('$') else {
            out.push('$');
            out.push_str(after);
            return out;
        };
        let token = &after[..end];
        if token.is_empty() {
            out.push('$');
        } else if token == "RepresentationID" {
            out.push_str(rep_id);
        } else if let Some(fmt) = token.strip_prefix("Number") {
            out.push_str(&format_dash_num(number, fmt));
        } else if let Some(fmt) = token.strip_prefix("Bandwidth") {
            out.push_str(&format_dash_num(bw, fmt));
        } else if let Some(fmt) = token.strip_prefix("Time") {
            out.push_str(&format_dash_num(time, fmt));
        } else {
            out.push('$');
            out.push_str(token);
            out.push('$');
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn format_dash_num(val: u64, fmt: &str) -> String {
    if let Some(spec) = fmt.strip_prefix('%') {
        if let Some(digits) = spec.strip_suffix('d') {
            if let Ok(width) = digits.trim_start_matches('0').parse::<usize>() {
                if digits.starts_with('0') {
                    return format!("{val:0width$}");
                }
                return format!("{val:width$}");
            }
        }
    }
    val.to_string()
}

fn is_mp4_rep(mime: &str, codecs: &str) -> bool {
    let m = mime.to_ascii_lowercase();
    let c = codecs.to_ascii_lowercase();
    m.contains("mp4") || c.starts_with("avc") || c.starts_with("hvc") || c.starts_with("hev") || c.starts_with("mp4a")
}

fn has_drm(node: &XmlNode) -> bool {
    node.children("ContentProtection").next().is_some()
}

fn plain_seg(url: String, range: Option<(i64, i64)>) -> Segment {
    Segment { url, range, key: None, seq: 0 }
}

fn resolve_base(parent: &str, node: &XmlNode) -> String {
    match node.child_text("BaseURL") {
        Some(b) => resolve_url(parent, b),
        None => parent.to_string(),
    }
}

fn build_template_segments(
    tpl: &XmlNode,
    base_url: &str,
    rep_id: &str,
    bw: u64,
    period_secs: f64,
) -> Option<Vec<Segment>> {
    let mut segs = Vec::new();
    let start_num = tpl.attr("startNumber").and_then(|v| v.parse::<u64>().ok()).unwrap_or(1);
    let timescale = tpl.attr("timescale").and_then(|v| v.parse::<u64>().ok()).filter(|v| *v > 0).unwrap_or(1);
    if let Some(init) = tpl.attr("initialization") {
        let u = expand_template(init, rep_id, bw, start_num, 0);
        segs.push(plain_seg(resolve_url(base_url, &u), None));
    }
    let media = tpl.attr("media")?;
    if let Some(tl) = tpl.child("SegmentTimeline") {
        let mut t = 0u64;
        let mut num = start_num;
        let max_segs = 10_000usize;
        for s in tl.children("S") {
            if let Some(explicit_t) = s.attr("t").and_then(|v| v.parse::<u64>().ok()) {
                t = explicit_t;
            }
            let d = s.attr("d").and_then(|v| v.parse::<u64>().ok()).filter(|v| *v > 0)?;
            let r = s.attr("r").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            let repeats = if r < 0 {
                let total_ticks = (period_secs * timescale as f64).round().max(0.0) as u64;
                total_ticks.saturating_sub(t).div_ceil(d).max(1) as usize
            } else {
                (r as usize).saturating_add(1)
            };
            for _ in 0..repeats {
                if segs.len() >= max_segs {
                    return None;
                }
                let u = expand_template(media, rep_id, bw, num, t);
                segs.push(plain_seg(resolve_url(base_url, &u), None));
                t = t.saturating_add(d);
                num = num.saturating_add(1);
            }
        }
    } else {
        let d = tpl.attr("duration").and_then(|v| v.parse::<u64>().ok()).filter(|v| *v > 0)?;
        if period_secs <= 0.0 {
            return None;
        }
        let count = ((period_secs * timescale as f64) / d as f64).ceil().max(1.0) as usize;
        if count > 10_000 {
            return None;
        }
        for i in 0..count {
            let num = start_num.saturating_add(i as u64);
            let time = (i as u64).saturating_mul(d);
            let u = expand_template(media, rep_id, bw, num, time);
            segs.push(plain_seg(resolve_url(base_url, &u), None));
        }
    }
    (!segs.is_empty()).then_some(segs)
}

fn build_list_segments(list: &XmlNode, base_url: &str) -> Option<Vec<Segment>> {
    let mut segs = Vec::new();
    if let Some(init) = list.child("Initialization") {
        let u = init.attr("sourceURL").map_or_else(|| base_url.to_string(), |s| resolve_url(base_url, s));
        let r = init.attr("range").and_then(parse_dash_range);
        segs.push(plain_seg(u, r));
    }
    for su in list.children("SegmentURL") {
        let u = su.attr("media").map_or_else(|| base_url.to_string(), |s| resolve_url(base_url, s));
        let r = su.attr("mediaRange").and_then(parse_dash_range);
        segs.push(plain_seg(u, r));
    }
    (!segs.is_empty()).then_some(segs)
}

/// Parses an MPEG-DASH `.mpd` manifest into non-DRM VOD video and audio representations.
pub fn parse_mpd(mpd_url: &str, xml: &str) -> Fallible<DashManifest> {
    let root = parse_xml(xml).ok_or(FAILED)?;
    if !root.local_name().eq_ignore_ascii_case("MPD") {
        return Err(FAILED);
    }
    let live = root.attr("type").is_some_and(|t| t.eq_ignore_ascii_case("dynamic"));
    let mpd_dur = root.attr("mediaPresentationDuration").map_or(0.0, parse_iso_duration);
    let mpd_base = resolve_base(mpd_url, &root);

    let mut out = DashManifest { live, duration: mpd_dur, ..Default::default() };
    let mut saw_drm = false;

    for period in root.children("Period") {
        let period_base = resolve_base(&mpd_base, period);
        let period_dur = period.attr("duration").map_or(mpd_dur, parse_iso_duration);
        for aset in period.children("AdaptationSet") {
            let aset_base = resolve_base(&period_base, aset);
            let aset_drm = has_drm(aset);
            let aset_mime = aset.attr("mimeType").unwrap_or("");
            let aset_ct = aset.attr("contentType").unwrap_or("");
            let aset_codecs = aset.attr("codecs").unwrap_or("");
            let aset_tpl = aset.child("SegmentTemplate");
            let aset_list = aset.child("SegmentList");

            for rep in aset.children("Representation") {
                if aset_drm || has_drm(rep) {
                    saw_drm = true;
                    continue;
                }
                let mime = rep.attr("mimeType").unwrap_or(aset_mime);
                let codecs = rep.attr("codecs").unwrap_or(aset_codecs);
                let is_video = aset_ct.eq_ignore_ascii_case("video")
                    || mime.to_ascii_lowercase().starts_with("video/")
                    || rep.attr("width").is_some()
                    || rep.attr("height").is_some();
                let is_audio = aset_ct.eq_ignore_ascii_case("audio")
                    || mime.to_ascii_lowercase().starts_with("audio/");
                if !is_video && !is_audio {
                    continue;
                }
                let rep_id = rep.attr("id").unwrap_or("");
                let bw = rep.attr("bandwidth").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
                let width = rep.attr("width").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                let height = rep.attr("height").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                let rep_base = resolve_base(&aset_base, rep);

                let (segments, single_url) = if let Some(tpl) = rep.child("SegmentTemplate").or(aset_tpl) {
                    match build_template_segments(tpl, &rep_base, rep_id, bw, period_dur) {
                        Some(s) => (s, None),
                        None => continue,
                    }
                } else if let Some(list) = rep.child("SegmentList").or(aset_list) {
                    match build_list_segments(list, &rep_base) {
                        Some(s) => (s, None),
                        None => continue,
                    }
                } else if rep.child_text("BaseURL").is_some() || rep.child("SegmentBase").is_some() {
                    (Vec::new(), Some(rep_base))
                } else {
                    continue;
                };

                let quality = if is_video {
                    resolution_label(width, height)
                } else if bw > 0 {
                    format!("{}k", bw / 1000)
                } else {
                    String::new()
                };
                let parsed = DashRep {
                    id: rep_id.to_string(),
                    bandwidth: bw,
                    quality,
                    is_mp4: is_mp4_rep(mime, codecs),
                    segments,
                    single_url,
                };
                if is_video {
                    out.videos.push(parsed);
                } else {
                    out.audios.push(parsed);
                }
            }
        }
        // Only download the first playable Period for VOD consistency.
        if !out.videos.is_empty() || !out.audios.is_empty() {
            if out.duration <= 0.0 && period_dur > 0.0 {
                out.duration = period_dur;
            }
            break;
        }
    }

    out.videos.sort_by(|a, b| {
        quality_rank(&b.quality)
            .cmp(&quality_rank(&a.quality))
            .then(b.is_mp4.cmp(&a.is_mp4))
            .then(b.bandwidth.cmp(&a.bandwidth))
    });
    out.audios.sort_by(|a, b| b.is_mp4.cmp(&a.is_mp4).then(b.bandwidth.cmp(&a.bandwidth)));
    out.drm_only = saw_drm && out.videos.is_empty() && out.audios.is_empty();
    Ok(out)
}

fn fetch_mpd(src: &Source, url: &str) -> Fallible<String> {
    let raw = fetch_bytes(src, url, None, &Job::dummy(), MAX_PLAYLIST_BYTES)?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    if text.contains("<MPD") || text.contains(":MPD") { Ok(text) } else { Err(FAILED) }
}

/// Reads a DASH `.mpd` manifest once so the Media Grabber menu can list qualities and duration.
pub fn probe_dash(item: &MediaItem, cookie: &str) -> Vec<MediaItem> {
    let known = MediaItem { probed: true, ..item.clone() };
    let Ok(xml) = fetch_mpd(&Source::new(item, cookie), &item.url) else { return vec![known] };
    let Ok(m) = parse_mpd(&item.url, &xml) else { return vec![known] };
    if m.drm_only || m.videos.is_empty() {
        return vec![MediaItem { duration: if m.live { 0.0 } else { m.duration }, ..known }];
    }
    let mut out: Vec<MediaItem> = Vec::new();
    for v in &m.videos {
        if out.len() < 6 && out.iter().all(|x| x.quality != v.quality) {
            out.push(MediaItem {
                canonical: format!("{}#{}", item.url, v.id),
                quality: v.quality.clone(),
                duration: if m.live { 0.0 } else { m.duration },
                ..known.clone()
            });
        }
    }
    if out.is_empty() { vec![known] } else { out }
}

fn save_rep(src: &Source, rep: &DashRep, file: &mut File, job: &Job, tag: &str, done: &mut i64, count: i64) -> Fallible<()> {
    if let Some(u) = &rep.single_url {
        fetch(src, u, None, file, job, None)?;
        *done += 1;
        job.total.store((job.got.load(Relaxed) as i128 * count as i128 / (*done).max(1) as i128) as i64, Relaxed);
        return Ok(());
    }
    let slot_dir = job
        .first_part()
        .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_else(std::env::temp_dir);
    let base_tag = format!("dash-{tag}-{}", std::process::id());
    crate::media::fetch_segments_parallel(rep.segments.len(), &slot_dir, &base_tag, job, (count, *done), file, |idx, sf| {
        let s = &rep.segments[idx];
        fetch(src, &s.url, s.range, sf, job, None)
    })?;
    *done += rep.segments.len() as i64;
    Ok(())
}

/// Downloads a non-DRM VOD DASH stream, muxing separate fMP4 video + audio into one `.mp4`.
pub fn download_dash(item: &MediaItem, src: &Source, file: &mut File, job: &Job) -> Fallible<(PathBuf, &'static str)> {
    let xml = fetch_mpd(src, &item.url)?;
    let m = parse_mpd(&item.url, &xml)?;
    if m.drm_only {
        return Err(LOCKED);
    }
    if m.live {
        return Err(LIVE);
    }
    let video = if !item.quality.is_empty() {
        m.videos.iter().find(|v| v.quality == item.quality).or_else(|| m.videos.first())
    } else {
        m.videos.first()
    };
    let Some(video) = video else {
        // Audio-only DASH stream.
        let Some(audio) = m.audios.first() else { return Err(REFUSED) };
        let mut done = 0i64;
        let count = audio.segments.len().max(1) as i64;
        save_rep(src, audio, file, job, "aonly", &mut done, count)?;
        let first = job.first_part().ok_or(FAILED)?;
        let ext = if audio.is_mp4 { "m4a" } else { "webm" };
        return Ok((first, ext));
    };

    // Prefer matching container when muxing separate audio.
    let audio = m
        .audios
        .iter()
        .find(|a| a.is_mp4 == video.is_mp4)
        .or_else(|| m.audios.first());

    if let Some(a) = audio {
        if !video.is_mp4 || !a.is_mp4 {
            return Err(SEPARATE);
        }
    }

    let v_count = if video.single_url.is_some() { 1 } else { video.segments.len() };
    let a_count = audio.map_or(0, |a| if a.single_url.is_some() { 1 } else { a.segments.len() });
    let count = (v_count + a_count).max(1) as i64;
    let mut done = 0i64;

    save_rep(src, video, file, job, "v", &mut done, count)?;
    let first = job.first_part().ok_or(FAILED)?;
    let Some(audio) = audio else {
        return Ok((first, if video.is_mp4 { "mp4" } else { "webm" }));
    };

    let (a_path, out_path) = (job.part("audio")?, job.part("mux")?);
    save_rep(src, audio, &mut File::create(&a_path).map_err(disk)?, job, "a", &mut done, count)?;
    mux_fmp4(&first, &a_path, &out_path, job)?;
    Ok((out_path, "mp4"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_iso_durations_and_templates() {
        assert!((parse_iso_duration("PT1H2M3.5S") - 3723.5).abs() < 0.001);
        assert!((parse_iso_duration("P0DT0H5M30S") - 330.0).abs() < 0.001);
        assert!((parse_iso_duration("PT45S") - 45.0).abs() < 0.001);
        assert_eq!(expand_template("chunk-$RepresentationID$-$Number%05d$.m4s", "v1", 800_000, 7, 0), "chunk-v1-00007.m4s");
        assert_eq!(expand_template("seg-$Time$.m4s", "a0", 128_000, 1, 90000), "seg-90000.m4s");
        assert_eq!(parse_dash_range("0-1023"), Some((0, 1024)));
    }

    #[test]
    fn parses_segment_template_vod_mpd_and_picks_best_tracks() {
        let mpd = r#"<?xml version="1.0" encoding="UTF-8"?>
<MPD type="static" mediaPresentationDuration="PT12S">
  <Period duration="PT12S">
    <AdaptationSet contentType="video" mimeType="video/mp4">
      <SegmentTemplate timescale="1" duration="4" startNumber="1" initialization="init-$RepresentationID$.m4s" media="seg-$RepresentationID$-$Number%03d$.m4s"/>
      <Representation id="v360" width="640" height="360" bandwidth="500000" codecs="avc1.4d401e"/>
      <Representation id="v720" width="1280" height="720" bandwidth="1500000" codecs="avc1.4d401f"/>
    </AdaptationSet>
    <AdaptationSet contentType="audio" mimeType="audio/mp4">
      <SegmentTemplate timescale="1" duration="4" startNumber="1" initialization="init-$RepresentationID$.m4s" media="seg-$RepresentationID$-$Number%03d$.m4s"/>
      <Representation id="a128" bandwidth="128000" codecs="mp4a.40.2"/>
    </AdaptationSet>
  </Period>
</MPD>"#;
        let parsed = parse_mpd("https://ocw.example.edu/lecture1/manifest.mpd", mpd).unwrap();
        assert!(!parsed.live && !parsed.drm_only);
        assert!((parsed.duration - 12.0).abs() < 0.01);
        assert_eq!(parsed.videos.len(), 2);
        assert_eq!(parsed.videos[0].quality, "720p");
        assert_eq!(parsed.videos[0].segments.len(), 4); // init + 3 segments
        assert_eq!(parsed.videos[0].segments[0].url, "https://ocw.example.edu/lecture1/init-v720.m4s");
        assert_eq!(parsed.videos[0].segments[3].url, "https://ocw.example.edu/lecture1/seg-v720-003.m4s");
        assert_eq!(parsed.audios.len(), 1);
        assert_eq!(parsed.audios[0].id, "a128");
    }

    #[test]
    fn parses_segment_timeline_and_rejects_drm_or_live() {
        let tl_mpd = r#"<MPD type="static" mediaPresentationDuration="PT10S">
  <Period>
    <AdaptationSet contentType="video" mimeType="video/mp4">
      <Representation id="v1" width="640" height="360" bandwidth="400000">
        <SegmentTemplate timescale="1000" initialization="v-init.mp4" media="v-$Time$.m4s">
          <SegmentTimeline><S t="0" d="4000" r="1"/><S d="2000"/></SegmentTimeline>
        </SegmentTemplate>
      </Representation>
    </AdaptationSet>
  </Period>
</MPD>"#;
        let m = parse_mpd("https://edu.test/v/out.mpd", tl_mpd).unwrap();
        assert_eq!(m.videos[0].segments.len(), 4);
        assert_eq!(m.videos[0].segments[1].url, "https://edu.test/v/v-0.m4s");
        assert_eq!(m.videos[0].segments[2].url, "https://edu.test/v/v-4000.m4s");
        assert_eq!(m.videos[0].segments[3].url, "https://edu.test/v/v-8000.m4s");

        let drm_mpd = r#"<MPD type="static" mediaPresentationDuration="PT10S">
  <Period>
    <AdaptationSet contentType="video" mimeType="video/mp4">
      <ContentProtection schemeIdUri="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed"/>
      <Representation id="v1" width="640" height="360" bandwidth="400000"><BaseURL>enc.mp4</BaseURL></Representation>
    </AdaptationSet>
  </Period>
</MPD>"#;
        assert!(parse_mpd("https://edu.test/drm.mpd", drm_mpd).unwrap().drm_only);

        let live_mpd = r#"<MPD type="dynamic"><Period/></MPD>"#;
        assert!(parse_mpd("https://edu.test/live.mpd", live_mpd).unwrap().live);
    }
}
