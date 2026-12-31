pub fn escape_toast_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        if c.is_control() && c != '\n' && c != '\t' {
            continue;
        }
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

pub fn build_toast_xml(title: &str, body: &str) -> String {
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escape_toast_xml(title),
        escape_toast_xml(body)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_xml_and_strips_control_chars() {
        let xml = build_toast_xml("Download <ok>&1", "File\0 \"a.zip\"");
        assert!(xml.contains("Download &lt;ok&gt;&amp;1"));
        assert!(xml.contains("File &quot;a.zip&quot;"));
        assert!(!xml.contains('\0'));
    }
}
