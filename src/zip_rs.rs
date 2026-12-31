//! Minimal, zero-dependency, pure-Rust ZIP archive reader + RFC 1951 DEFLATE decompressor.
//! Supports Stored (method 0) and Deflated (method 8: uncompressed, fixed Huffman, dynamic Huffman).
//! Guards against zip bombs and path traversal.

use std::collections::HashMap;

const MAX_ENTRY_BYTES: usize = 48 * 1024 * 1024;
const EOCD_SIG: u32 = 0x0605_4b50;
const CDFH_SIG: u32 = 0x0201_4b50;
const LFH_SIG: u32 = 0x0403_4b50;

#[derive(Clone, Debug)]
struct ZipEntry {
    method: u16,
    comp_size: usize,
    uncomp_size: usize,
    local_offset: usize,
}

pub struct ZipArchive {
    data: Vec<u8>,
    entries: HashMap<String, ZipEntry>,
    order: Vec<String>,
}

impl ZipArchive {
    pub fn open(data: Vec<u8>) -> Result<Self, String> {
        let eocd = find_eocd(&data).ok_or_else(|| "Not a valid ZIP/EPUB archive (missing EOCD)".to_string())?;
        let cd_size = u32_le(&data, eocd + 12)? as usize;
        let cd_offset = u32_le(&data, eocd + 16)? as usize;
        let cd_end = cd_offset.checked_add(cd_size).ok_or_else(|| "Corrupt ZIP central directory".to_string())?;
        if cd_end > data.len() {
            return Err("Truncated ZIP central directory".into());
        }

        let mut entries = HashMap::new();
        let mut order = Vec::new();
        let mut pos = cd_offset;
        while pos + 46 <= cd_end {
            if u32_le(&data, pos)? != CDFH_SIG {
                break;
            }
            let method = u16_le(&data, pos + 10)?;
            let comp_size = u32_le(&data, pos + 20)? as usize;
            let uncomp_size = u32_le(&data, pos + 24)? as usize;
            let name_len = u16_le(&data, pos + 28)? as usize;
            let extra_len = u16_le(&data, pos + 30)? as usize;
            let comment_len = u16_le(&data, pos + 32)? as usize;
            let local_offset = u32_le(&data, pos + 42)? as usize;

            let name_start = pos + 46;
            let name_end = name_start.checked_add(name_len).ok_or_else(|| "Bad ZIP entry name".to_string())?;
            if name_end > cd_end {
                return Err("Truncated ZIP entry name".into());
            }
            let raw_name = String::from_utf8_lossy(&data[name_start..name_end]).into_owned();
            let norm = normalize_zip_path(&raw_name);
            if !norm.is_empty() && !raw_name.ends_with('/') {
                order.push(norm.clone());
                entries.insert(
                    norm,
                    ZipEntry { method, comp_size, uncomp_size, local_offset },
                );
            }
            pos = name_end
                .checked_add(extra_len)
                .and_then(|p| p.checked_add(comment_len))
                .ok_or_else(|| "Bad ZIP entry offset".to_string())?;
        }

        Ok(Self { data, entries, order })
    }

    pub fn names(&self) -> &[String] {
        &self.order
    }

    pub fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        let key = normalize_zip_path(path);
        let entry = self
            .entries
            .get(&key)
            .or_else(|| {
                let low = key.to_ascii_lowercase();
                self.entries.iter().find(|(k, _)| k.to_ascii_lowercase() == low).map(|(_, v)| v)
            })
            .ok_or_else(|| format!("Entry not found in EPUB: {path}"))?;

        if entry.uncomp_size > MAX_ENTRY_BYTES {
            return Err("EPUB entry exceeds size limit".into());
        }
        let off = entry.local_offset;
        if off + 30 > self.data.len() || u32_le(&self.data, off)? != LFH_SIG {
            return Err("Corrupt ZIP local file header".into());
        }
        let name_len = u16_le(&self.data, off + 26)? as usize;
        let extra_len = u16_le(&self.data, off + 28)? as usize;
        let payload_start = off
            .checked_add(30)
            .and_then(|p| p.checked_add(name_len))
            .and_then(|p| p.checked_add(extra_len))
            .ok_or_else(|| "Bad ZIP payload offset".to_string())?;
        let payload_end = payload_start
            .checked_add(entry.comp_size)
            .ok_or_else(|| "Bad ZIP payload length".to_string())?;
        if payload_end > self.data.len() {
            return Err("Truncated ZIP payload".into());
        }
        let payload = &self.data[payload_start..payload_end];

        match entry.method {
            0 => Ok(payload.to_vec()),
            8 => inflate_deflate(payload, entry.uncomp_size.min(MAX_ENTRY_BYTES)),
            m => Err(format!("Unsupported ZIP compression method: {m}")),
        }
    }

    pub fn read_string(&self, path: &str) -> Result<String, String> {
        let bytes = self.read(path)?;
        let s = String::from_utf8_lossy(&bytes);
        Ok(s.strip_prefix('\u{feff}').unwrap_or(&s).to_string())
    }
}

pub fn normalize_zip_path(raw: &str) -> String {
    let decoded = percent_decode(raw);
    let unified = decoded.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for seg in unified.split('/') {
        match seg {
            "" | "." => {}
            ".." => { parts.pop(); }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn find_eocd(data: &[u8]) -> Option<usize> {
    if data.len() < 22 {
        return None;
    }
    let min = data.len().saturating_sub(22 + 65535);
    let mut i = data.len() - 22;
    loop {
        if u32_le(data, i).ok() == Some(EOCD_SIG) {
            return Some(i);
        }
        if i == min {
            return None;
        }
        i -= 1;
    }
}

fn u16_le(data: &[u8], off: usize) -> Result<u16, String> {
    let s = data.get(off..off + 2).ok_or_else(|| "Unexpected EOF".to_string())?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn u32_le(data: &[u8], off: usize) -> Result<u32, String> {
    let s = data.get(off..off + 4).ok_or_else(|| "Unexpected EOF".to_string())?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

// ============================================================================
// Pure-Rust RFC 1951 DEFLATE Inflater
// ============================================================================

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u64,
    bits: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0, buf: 0, bits: 0 }
    }

    #[inline]
    fn fill(&mut self, need: u32) {
        while self.bits < need && self.pos < self.data.len() {
            self.buf |= (self.data[self.pos] as u64) << self.bits;
            self.pos += 1;
            self.bits += 8;
        }
    }

    #[inline]
    fn read_bits(&mut self, n: u32) -> Result<u32, String> {
        if n == 0 {
            return Ok(0);
        }
        self.fill(n);
        if self.bits < n {
            return Err("Truncated DEFLATE bitstream".into());
        }
        let val = (self.buf & ((1u64 << n) - 1)) as u32;
        self.buf >>= n;
        self.bits -= n;
        Ok(val)
    }

    fn align_byte(&mut self) {
        let drop = self.bits % 8;
        self.buf >>= drop;
        self.bits -= drop;
    }

    fn read_bytes(&mut self, n: usize) -> Result<Vec<u8>, String> {
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(self.read_bits(8)? as u8);
        }
        Ok(out)
    }
}

struct HuffTable {
    max_len: usize,
    /// Lookup by reversed code bits? No: fast canonical decode using counts + symbols.
    counts: [u32; 16],
    symbols: Vec<u16>,
}

impl HuffTable {
    fn build(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u32; 16];
        let mut max_len = 0usize;
        for &l in lengths {
            let l = l as usize;
            if l > 15 {
                return Err("Invalid Huffman code length".into());
            }
            if l > 0 {
                counts[l] += 1;
                if l > max_len {
                    max_len = l;
                }
            }
        }
        let mut offsets = [0usize; 16];
        let mut total = 0usize;
        for len in 1..=15 {
            offsets[len] = total;
            total += counts[len] as usize;
        }
        let mut symbols = vec![0u16; total];
        for (sym, &l) in lengths.iter().enumerate() {
            let l = l as usize;
            if l > 0 {
                symbols[offsets[l]] = sym as u16;
                offsets[l] += 1;
            }
        }
        Ok(Self { max_len, counts, symbols })
    }

    #[inline]
    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, String> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0usize;
        for len in 1..=self.max_len {
            code |= br.read_bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return self
                    .symbols
                    .get(index + (code - first) as usize)
                    .copied()
                    .ok_or_else(|| "Corrupt Huffman symbol".to_string());
            }
            index += count as usize;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("Invalid Huffman code in DEFLATE stream".into())
    }
}

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31,
    35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LEN_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2,
    3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193,
    257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6,
    7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
];
const CODE_LEN_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

fn fixed_tables() -> Result<(HuffTable, HuffTable), String> {
    let mut lit = [0u8; 288];
    lit[0..144].fill(8);
    lit[144..256].fill(9);
    lit[256..280].fill(7);
    lit[280..288].fill(8);
    let dist = [5u8; 32];
    Ok((HuffTable::build(&lit)?, HuffTable::build(&dist)?))
}

fn dynamic_tables(br: &mut BitReader<'_>) -> Result<(HuffTable, HuffTable), String> {
    let hlit = br.read_bits(5)? as usize + 257;
    let hdist = br.read_bits(5)? as usize + 1;
    let hclen = br.read_bits(4)? as usize + 4;
    let mut cl_lens = [0u8; 19];
    for i in 0..hclen {
        cl_lens[CODE_LEN_ORDER[i]] = br.read_bits(3)? as u8;
    }
    let cl_table = HuffTable::build(&cl_lens)?;
    let total = hlit + hdist;
    let mut lens = Vec::with_capacity(total);
    while lens.len() < total {
        let sym = cl_table.decode(br)?;
        match sym {
            0..=15 => lens.push(sym as u8),
            16 => {
                let rep = br.read_bits(2)? as usize + 3;
                let prev = *lens.last().ok_or_else(|| "Invalid repeat code".to_string())?;
                for _ in 0..rep {
                    if lens.len() >= total { break; }
                    lens.push(prev);
                }
            }
            17 => {
                let rep = br.read_bits(3)? as usize + 3;
                lens.resize((lens.len() + rep).min(total), 0);
            }
            18 => {
                let rep = br.read_bits(7)? as usize + 11;
                lens.resize((lens.len() + rep).min(total), 0);
            }
            _ => return Err("Invalid code length symbol".into()),
        }
    }
    let lit = HuffTable::build(&lens[..hlit])?;
    let dist = HuffTable::build(&lens[hlit..hlit + hdist])?;
    Ok((lit, dist))
}

pub fn inflate_deflate(input: &[u8], hint: usize) -> Result<Vec<u8>, String> {
    let mut br = BitReader::new(input);
    let mut out = Vec::with_capacity(hint.min(1024 * 1024));
    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                br.align_byte();
                let len = br.read_bits(16)? as u16;
                let nlen = br.read_bits(16)? as u16;
                if len != !nlen {
                    return Err("DEFLATE stored block length mismatch".into());
                }
                if out.len() + len as usize > MAX_ENTRY_BYTES {
                    return Err("DEFLATE output exceeds size limit".into());
                }
                out.extend_from_slice(&br.read_bytes(len as usize)?);
            }
            1 | 2 => {
                let (lit, dist) = if btype == 1 { fixed_tables()? } else { dynamic_tables(&mut br)? };
                loop {
                    let sym = lit.decode(&mut br)? as usize;
                    if sym < 256 {
                        if out.len() >= MAX_ENTRY_BYTES {
                            return Err("DEFLATE output exceeds size limit".into());
                        }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else if sym <= 285 {
                        let li = sym - 257;
                        let length = LEN_BASE[li] as usize + br.read_bits(LEN_EXTRA[li])? as usize;
                        let di = dist.decode(&mut br)? as usize;
                        if di >= DIST_BASE.len() {
                            return Err("Invalid DEFLATE distance symbol".into());
                        }
                        let distance = DIST_BASE[di] as usize + br.read_bits(DIST_EXTRA[di])? as usize;
                        if distance == 0 || distance > out.len() {
                            return Err("Invalid DEFLATE back-reference".into());
                        }
                        if out.len() + length > MAX_ENTRY_BYTES {
                            return Err("DEFLATE output exceeds size limit".into());
                        }
                        for _ in 0..length {
                            let b = out[out.len() - distance];
                            out.push(b);
                        }
                    } else {
                        return Err("Invalid DEFLATE literal/length symbol".into());
                    }
                }
            }
            _ => return Err("Reserved DEFLATE block type".into()),
        }
        if bfinal != 0 {
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) fn build_stored_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();
    for (name, data) in files {
        let off = out.len() as u32;
        let nb = name.as_bytes();
        // Local file header
        out.extend_from_slice(&LFH_SIG.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes());  // flags
        out.extend_from_slice(&0u16.to_le_bytes());  // method = stored
        out.extend_from_slice(&0u32.to_le_bytes());  // mod time/date
        out.extend_from_slice(&0u32.to_le_bytes());  // crc (unused)
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(nb);
        out.extend_from_slice(data);

        // Central directory header
        cd.extend_from_slice(&CDFH_SIG.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&off.to_le_bytes());
        cd.extend_from_slice(nb);
    }
    let cd_off = out.len() as u32;
    let cd_len = cd.len() as u32;
    out.extend_from_slice(&cd);
    out.extend_from_slice(&EOCD_SIG.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_len.to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_stored_zip_and_normalizes_paths() {
        let raw = build_stored_zip(&[
            ("META-INF/container.xml", b"<container/>"),
            ("OEBPS/ch%201.xhtml", b"<p>Hello</p>"),
        ]);
        let z = ZipArchive::open(raw).unwrap();
        assert_eq!(z.read_string("META-INF/container.xml").unwrap(), "<container/>");
        assert_eq!(z.read_string("OEBPS/ch 1.xhtml").unwrap(), "<p>Hello</p>");
        assert_eq!(normalize_zip_path("OEBPS/text/../images/cover.jpg"), "OEBPS/images/cover.jpg");
    }

    #[test]
    fn inflates_stored_fixed_and_dynamic_huffman_deflate() {
        // BFINAL=1, BTYPE=00 (stored), LEN=5, NLEN=!5, "hello"
        let stored = [0x01, 0x05, 0x00, 0xfa, 0xff, b'h', b'e', b'l', b'l', b'o'];
        assert_eq!(inflate_deflate(&stored, 5).unwrap(), b"hello");

        // Real raw deflate (fixed Huffman) generated by zlib
        let fixed: [u8; 25] = [243,72,205,201,201,215,81,112,42,202,47,47,206,87,112,13,8,117,82,84,240,192,20,3,0];
        let out = inflate_deflate(&fixed, 40).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "Hello, Browso EPUB! Hello, Browso EPUB!");

        // Real raw deflate (dynamic Huffman) generated by zlib
        let dyn_buf: [u8; 80] = [237,204,217,17,128,32,12,5,192,86,158,13,88,132,51,254,51,12,22,128,26,197,51,26,192,171,122,27,201,22,176,46,16,206,60,117,11,90,225,123,199,192,15,230,188,29,17,124,145,32,5,194,234,191,23,61,143,37,76,22,130,205,49,161,54,77,5,75,190,39,41,224,244,208,67,15,61,244,192,15];
        let out2 = inflate_deflate(&dyn_buf, 1400).unwrap();
        let expected2 = "The quick brown fox jumps over the lazy dog. Pure Rust EPUB Reader! ".repeat(20);
        assert_eq!(String::from_utf8(out2).unwrap(), expected2);
    }
}
