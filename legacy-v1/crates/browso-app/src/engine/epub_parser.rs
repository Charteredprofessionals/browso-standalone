//! EPUB 3.0+ parser for extracting metadata, table of contents, and content.
//! Handles ZIP extraction, OPF parsing, and XHTML content processing.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, BufReader};
use std::path::{Path, PathBuf};

use zip::ZipArchive;

#[derive(Debug, Clone)]
pub struct EpubBook {
    pub metadata: EpubMetadata,
    pub spine: Vec<SpineItem>,
    pub toc: Vec<TocEntry>,
    pub resources: HashMap<String, Vec<u8>>,
    pub cover_image: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct EpubMetadata {
    pub title: String,
    pub author: String,
    pub language: String,
    pub publisher: String,
    pub identifier: String,
    pub cover_href: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SpineItem {
    pub id: String,
    pub href: String,
    pub media_type: String,
}

#[derive(Debug, Clone)]
pub struct TocEntry {
    pub label: String,
    pub href: String,
    pub level: usize,
    pub children: Vec<TocEntry>,
}

#[derive(Debug, Clone)]
pub struct TextRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub level: u8, // 0 = normal, 1-6 = heading level
}

impl EpubBook {
    /// Parse an EPUB file from the filesystem.
    pub fn from_path(path: &Path) -> Result<Self, String> {
        let file = File::open(path)
            .map_err(|e| format!("Failed to open EPUB file: {e}"))?;
        let mut archive = ZipArchive::new(file)
            .map_err(|e| format!("Invalid EPUB archive: {e}"))?;

        // 1. Verify mimetype
        Self::verify_mimetype(&mut archive)?;

        // 2. Parse META-INF/container.xml to find OPF file
        let container = Self::parse_container(&mut archive)?;

        // 3. Parse OPF (package document)
        let opf_content = Self::read_archive_file(&mut archive, &container.opf_path)?;
        let opf = Self::parse_opf(&opf_content, &container.opf_path)?;

        // 4. Load spine items content
        let spine = Self::load_spine_content(&mut archive, &opf.spine, &opf.base_path)?;

        // 5. Parse navigation document or NCX for table of contents
        let toc = if let Some(nav_href) = opf.nav_href {
            Self::parse_nav_document(&mut archive, &nav_href, &opf.base_path)?
        } else if let Some(ncx_href) = opf.ncx_href {
            Self::parse_ncx_document(&mut archive, &ncx_href, &opf.base_path)?
        } else {
            Vec::new()
        };

        // 6. Load resources (images, fonts, stylesheets)
        let resources = Self::load_resources(&mut archive, &opf.manifest)?;

        // 7. Load cover image if specified
        let cover_image = if let Some(cover_id) = &opf.metadata.cover_href {
            if let Some(data) = resources.get(cover_id) {
                Some(data.clone())
            } else {
                None
            }
        } else {
            None
        };

        Ok(Self {
            metadata: opf.metadata,
            spine,
            toc,
            resources,
            cover_image,
        })
    }

    fn verify_mimetype(archive: &mut ZipArchive<File>) -> Result<(), String> {
        let mut file = archive
            .by_name("mimetype")
            .map_err(|_| "Missing mimetype file")?;

        let mut content = String::new();
        file.read_to_string(&mut content)
            .map_err(|e| format!("Failed to read mimetype: {e}"))?;

        if content.trim() != "application/epub+zip" {
            return Err(format!("Invalid mimetype: {}", content.trim()));
        }

        Ok(())
    }

    fn parse_container(archive: &mut ZipArchive<File>) -> Result<Container, String> {
        let content = Self::read_archive_file(archive, "META-INF/container.xml")?;
        
        // Simple XML parsing for container.xml
        // Format: <rootfiles><rootfile full-path="OEBPS/content.opf" ... /></rootfiles>
        let opf_path = content
            .split("full-path=\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .ok_or("Could not find OPF path in container.xml")?
            .to_string();

        Ok(Container { opf_path })
    }

    fn parse_opf(content: &str, opf_path: &str) -> Result<OpfDocument, String> {
        let base_path = Path::new(opf_path)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();

        // Parse metadata
        let metadata = Self::parse_opf_metadata(content)?;

        // Parse manifest
        let manifest = Self::parse_opf_manifest(content, &base_path)?;

        // Parse spine
        let spine = Self::parse_opf_spine(content, &manifest)?;

        // Find navigation document (EPUB 3) or NCX (EPUB 2)
        let nav_href = manifest.iter()
            .find(|(_, item)| item.properties.contains("nav"))
            .map(|(_, item)| item.href.clone());

        let ncx_href = manifest.iter()
            .find(|(_, item)| item.media_type == "application/x-dtbncx+xml")
            .map(|(_, item)| item.href.clone());

        Ok(OpfDocument {
            metadata,
            manifest,
            spine,
            nav_href,
            ncx_href,
            base_path,
        })
    }

    fn parse_opf_metadata(content: &str) -> Result<EpubMetadata, String> {
        let title = Self::extract_xml_tag(content, "dc:title")
            .unwrap_or_else(|| "Untitled".to_string());
        let author = Self::extract_xml_tag(content, "dc:creator")
            .unwrap_or_else(|| "Unknown".to_string());
        let language = Self::extract_xml_tag(content, "dc:language")
            .unwrap_or_else(|| "en".to_string());
        let publisher = Self::extract_xml_tag(content, "dc:publisher")
            .unwrap_or_default();
        let identifier = Self::extract_xml_tag(content, "dc:identifier")
            .unwrap_or_default();

        // Find cover image reference
        let cover_href = Self::extract_cover_href(content);

        Ok(EpubMetadata {
            title,
            author,
            language,
            publisher,
            identifier,
            cover_href,
        })
    }

    fn parse_opf_manifest(content: &str, base_path: &str) -> Result<HashMap<String, ManifestItem>, String> {
        let mut manifest = HashMap::new();

        // Extract <manifest> section
        let manifest_section = content
            .split("<manifest")
            .nth(1)
            .and_then(|s| s.split("</manifest>").next())
            .ok_or("No manifest section found")?;

        // Parse each <item> entry
        for line in manifest_section.lines() {
            if line.contains("<item") {
                if let Some(id) = Self::extract_xml_attr(line, "id") {
                    if let Some(href) = Self::extract_xml_attr(line, "href") {
                        let media_type = Self::extract_xml_attr(line, "media-type")
                            .unwrap_or_else(|| "application/octet-stream".to_string());
                        let properties = Self::extract_xml_attr(line, "properties")
                            .unwrap_or_default();

                        let full_href = if base_path.is_empty() {
                            href
                        } else {
                            format!("{}/{}", base_path, href)
                        };

                        manifest.insert(
                            id.clone(),
                            ManifestItem {
                                id,
                                href: full_href,
                                media_type,
                                properties,
                            },
                        );
                    }
                }
            }
        }

        Ok(manifest)
    }

    fn parse_opf_spine(content: &str, manifest: &HashMap<String, ManifestItem>) -> Result<Vec<SpineItem>, String> {
        let mut spine = Vec::new();

        // Extract <spine> section
        let spine_section = content
            .split("<spine")
            .nth(1)
            .and_then(|s| s.split("</spine>").next())
            .ok_or("No spine section found")?;

        // Parse each <itemref> entry
        for line in spine_section.lines() {
            if line.contains("<itemref") {
                if let Some(idref) = Self::extract_xml_attr(line, "idref") {
                    if let Some(item) = manifest.get(&idref) {
                        spine.push(SpineItem {
                            id: item.id.clone(),
                            href: item.href.clone(),
                            media_type: item.media_type.clone(),
                        });
                    }
                }
            }
        }

        Ok(spine)
    }

    fn load_spine_content(
        archive: &mut ZipArchive<File>,
        spine: &[SpineItem],
        base_path: &str,
    ) -> Result<Vec<SpineItem>, String> {
        // For now, just return spine items without loading content
        // Content will be loaded on-demand during rendering
        Ok(spine.to_vec())
    }

    fn parse_nav_document(
        archive: &mut ZipArchive<File>,
        nav_href: &str,
        base_path: &str,
    ) -> Result<Vec<TocEntry>, String> {
        let content = Self::read_archive_file(archive, nav_href)?;
        
        // Parse EPUB 3 navigation document (XHTML with <nav> element)
        let mut toc = Vec::new();
        
        // Extract <nav epub:type="toc"> section
        if let Some(nav_section) = content.split(r#"epub:type="toc""#).nth(1) {
            if let Some(ol_section) = nav_section.split("<ol").nth(1) {
                if let Some(list_content) = ol_section.split("</ol>").next() {
                    toc = Self::parse_nav_list(list_content, 0);
                }
            }
        }

        Ok(toc)
    }

    fn parse_nav_list(content: &str, level: usize) -> Vec<TocEntry> {
        let mut entries = Vec::new();
        let mut current_pos = 0;

        while let Some(li_start) = content[current_pos..].find("<li") {
            let abs_start = current_pos + li_start;
            if let Some(li_end) = content[abs_start..].find("</li>") {
                let li_content = &content[abs_start..abs_start + li_end];

                // Extract <a> tag
                if let Some(a_start) = li_content.find("<a") {
                    if let Some(a_end) = li_content[a_start..].find("</a>") {
                        let a_content = &li_content[a_start..a_start + a_end];
                        
                        if let Some(href) = Self::extract_xml_attr(a_content, "href") {
                            let label = a_content
                                .split('>')
                                .nth(1)
                                .unwrap_or("")
                                .trim()
                                .to_string();

                            let mut entry = TocEntry {
                                label,
                                href,
                                level,
                                children: Vec::new(),
                            };

                            // Check for nested <ol>
                            if let Some(nested_ol) = li_content.split("<ol").nth(1) {
                                if let Some(nested_content) = nested_ol.split("</ol>").next() {
                                    entry.children = Self::parse_nav_list(nested_content, level + 1);
                                }
                            }

                            entries.push(entry);
                        }
                    }
                }

                current_pos = abs_start + li_end + 5;
            } else {
                break;
            }
        }

        entries
    }

    fn parse_ncx_document(
        archive: &mut ZipArchive<File>,
        ncx_href: &str,
        base_path: &str,
    ) -> Result<Vec<TocEntry>, String> {
        let content = Self::read_archive_file(archive, ncx_href)?;
        
        // Parse EPUB 2 NCX document
        let mut toc = Vec::new();

        if let Some(nav_map) = content.split("<navMap").nth(1) {
            if let Some(nav_content) = nav_map.split("</navMap>").next() {
                toc = Self::parse_ncx_navpoints(nav_content, 0);
            }
        }

        Ok(toc)
    }

    fn parse_ncx_navpoints(content: &str, level: usize) -> Vec<TocEntry> {
        let mut entries = Vec::new();
        let mut current_pos = 0;

        while let Some(np_start) = content[current_pos..].find("<navPoint") {
            let abs_start = current_pos + np_start;
            if let Some(np_end) = content[abs_start..].find("</navPoint>") {
                let np_content = &content[abs_start..abs_start + np_end];

                // Extract navLabel
                let label = if let Some(text_start) = np_content.find("<text>") {
                    if let Some(text_end) = np_content[text_start..].find("</text>") {
                        np_content[text_start + 6..text_start + text_end]
                            .trim()
                            .to_string()
                    } else {
                        "Untitled".to_string()
                    }
                } else {
                    "Untitled".to_string()
                };

                // Extract content src
                let href = Self::extract_xml_attr(np_content, "src")
                    .unwrap_or_default();

                let mut entry = TocEntry {
                    label,
                    href,
                    level,
                    children: Vec::new(),
                };

                // Parse nested navPoints
                if np_content.contains("<navPoint") {
                    // Find content between first <navPoint and last </navPoint> (excluding current)
                    if let Some(nested_start) = np_content.find("<navPoint") {
                        let nested_content = &np_content[nested_start..];
                        entry.children = Self::parse_ncx_navpoints(nested_content, level + 1);
                    }
                }

                entries.push(entry);

                current_pos = abs_start + np_end + 11;
            } else {
                break;
            }
        }

        entries
    }

    fn load_resources(
        archive: &mut ZipArchive<File>,
        manifest: &HashMap<String, ManifestItem>,
    ) -> Result<HashMap<String, Vec<u8>>, String> {
        let mut resources = HashMap::new();

        for (id, item) in manifest {
            // Load images, fonts, and stylesheets
            if item.media_type.starts_with("image/")
                || item.media_type.starts_with("font/")
                || item.media_type.starts_with("text/css")
            {
                if let Ok(data) = Self::read_archive_file_bytes(archive, &item.href) {
                    resources.insert(id.clone(), data);
                }
            }
        }

        Ok(resources)
    }

    fn extract_cover_href(content: &str) -> Option<String> {
        // Look for <meta name="cover" content="cover-image"/>
        if let Some(meta_start) = content.find(r#"name="cover""#) {
            let meta_line = &content[meta_start..meta_start + 200];
            if let Some(content_id) = Self::extract_xml_attr(meta_line, "content") {
                return Some(content_id);
            }
        }
        None
    }

    fn read_archive_file(archive: &mut ZipArchive<File>, path: &str) -> Result<String, String> {
        let mut file = archive
            .by_name(path)
            .map_err(|e| format!("File not found in archive: {} ({e})", path))?;

        let mut content = String::new();
        file.read_to_string(&mut content)
            .map_err(|e| format!("Failed to read file: {e}"))?;

        Ok(content)
    }

    fn read_archive_file_bytes(archive: &mut ZipArchive<File>, path: &str) -> Result<Vec<u8>, String> {
        let mut file = archive
            .by_name(path)
            .map_err(|e| format!("File not found in archive: {} ({e})", path))?;

        let mut content = Vec::new();
        file.read_to_end(&mut content)
            .map_err(|e| format!("Failed to read file: {e}"))?;

        Ok(content)
    }

    fn extract_xml_tag(content: &str, tag: &str) -> Option<String> {
        let open_tag = format!("<{}>", tag);
        let close_tag = format!("</{}>", tag);

        content
            .split(&open_tag)
            .nth(1)?
            .split(&close_tag)
            .next()
            .map(|s| Self::decode_html_entities(s.trim()))
    }

    fn extract_xml_attr(content: &str, attr: &str) -> Option<String> {
        let pattern = format!("{}=\"", attr);
        content
            .split(&pattern)
            .nth(1)?
            .split('"')
            .next()
            .map(|s| Self::decode_html_entities(s))
    }

    fn decode_html_entities(text: &str) -> String {
        text.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&#39;", "'")
    }

    /// Convert XHTML content to plain text runs for rendering.
    pub fn xhtml_to_text_runs(xhtml: &str) -> Vec<TextRun> {
        let mut runs = Vec::new();
        let mut current_text = String::new();
        let mut in_tag = false;
        let mut tag_name = String::new();
        let mut bold = false;
        let mut italic = false;
        let mut level = 0u8;

        for ch in xhtml.chars() {
            match ch {
                '<' => {
                    // Flush current text
                    if !current_text.is_empty() {
                        runs.push(TextRun {
                            text: current_text.trim().to_string(),
                            bold,
                            italic,
                            level,
                        });
                        current_text.clear();
                    }
                    in_tag = true;
                    tag_name.clear();
                }
                '>' => {
                    in_tag = false;
                    // Update formatting based on tag
                    let tag_lower = tag_name.to_lowercase();
                    if tag_lower.starts_with("h1") {
                        level = 1;
                    } else if tag_lower.starts_with("h2") {
                        level = 2;
                    } else if tag_lower.starts_with("h3") {
                        level = 3;
                    } else if tag_lower.starts_with("h4") {
                        level = 4;
                    } else if tag_lower.starts_with("h5") {
                        level = 5;
                    } else if tag_lower.starts_with("h6") {
                        level = 6;
                    } else if tag_lower.starts_with("/h") {
                        level = 0;
                    } else if tag_lower == "b" || tag_lower == "strong" {
                        bold = true;
                    } else if tag_lower == "/b" || tag_lower == "/strong" {
                        bold = false;
                    } else if tag_lower == "i" || tag_lower == "em" {
                        italic = true;
                    } else if tag_lower == "/i" || tag_lower == "/em" {
                        italic = false;
                    } else if tag_lower == "p" || tag_lower == "br" {
                        // Add paragraph break
                        if !current_text.is_empty() || !runs.is_empty() {
                            runs.push(TextRun {
                                text: "\n".to_string(),
                                bold,
                                italic,
                                level,
                            });
                        }
                    }
                }
                _ => {
                    if in_tag {
                        tag_name.push(ch);
                    } else {
                        current_text.push(ch);
                    }
                }
            }
        }

        // Flush remaining text
        if !current_text.is_empty() {
            runs.push(TextRun {
                text: current_text.trim().to_string(),
                bold,
                italic,
                level,
            });
        }

        runs
    }
}

struct Container {
    opf_path: String,
}

struct OpfDocument {
    metadata: EpubMetadata,
    manifest: HashMap<String, ManifestItem>,
    spine: Vec<SpineItem>,
    nav_href: Option<String>,
    ncx_href: Option<String>,
    base_path: String,
}

struct ManifestItem {
    id: String,
    href: String,
    media_type: String,
    properties: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_xml_extraction() {
        let xml = r#"<dc:title>The Great Gatsby</dc:title>"#;
        assert_eq!(
            EpubBook::extract_xml_tag(xml, "dc:title"),
            Some("The Great Gatsby".to_string())
        );
    }

    #[test]
    fn test_html_entity_decoding() {
        assert_eq!(
            EpubBook::decode_html_entities("Tom &amp; Jerry"),
            "Tom & Jerry"
        );
    }

    #[test]
    fn test_xhtml_to_text_runs() {
        let xhtml = "<p>Hello <b>world</b>!</p>";
        let runs = EpubBook::xhtml_to_text_runs(xhtml);
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[1].text, "world");
        assert!(runs[1].bold);
    }
}
