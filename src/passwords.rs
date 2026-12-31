//! Import passwords from a CSV file exported by a browser or password manager.
//!
//! They go into the web engine's own password store, in Madify's profile, encrypted exactly as the engine does it,
//! so that filling them in keeps working as with passwords saved in Madify. The engine must be off while writing.
//! Madify never reads passwords out of other browsers: the user exports the file there.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use windows::Win32::Foundation::HWND;

const VAULT_FILE: &str = "vault.bin";
static ENTRY_SEQ: AtomicU64 = AtomicU64::new(1);

/// A single saved login entry in Browso's local DPAPI-encrypted password vault.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VaultEntry {
    pub id: String,
    pub origin: String,
    pub username: String,
    pub password: String,
    pub updated_at: u64,
}

fn origin_key(origin: &str) -> String {
    origin.trim().trim_end_matches('/').to_ascii_lowercase()
}

fn next_entry_id(now: u64) -> String {
    let seq = ENTRY_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("pw-{now}-{seq}")
}

/// Load and decrypt the local password vault from `<dir>/vault.bin`.
/// Returns an empty list if the file is missing, unreadable, or corrupt.
pub fn load_vault(dir: &Path) -> Vec<VaultEntry> {
    let Ok(cipher) = std::fs::read(dir.join(VAULT_FILE)) else {
        return Vec::new();
    };
    let Some(mut plain) = crate::store::unprotect(&cipher) else {
        return Vec::new();
    };
    let entries = serde_json::from_slice::<Vec<VaultEntry>>(&plain).unwrap_or_default();
    plain.fill(0);
    entries
}

/// Encrypt and atomically save the local password vault to `<dir>/vault.bin` using Windows DPAPI.
/// Plaintext JSON is never written to disk.
pub fn save_vault(dir: &Path, entries: &[VaultEntry]) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let Ok(mut plain) = serde_json::to_vec(entries) else {
        return false;
    };
    let cipher = crate::store::protect(&plain);
    plain.fill(0);
    let Some(cipher) = cipher else {
        return false;
    };
    let tmp = dir.join(format!("{VAULT_FILE}.tmp"));
    let dst = dir.join(VAULT_FILE);
    std::fs::write(&tmp, &cipher)
        .and_then(|_| std::fs::rename(&tmp, &dst))
        .is_ok()
}

/// Insert a login into the vault, or update the existing entry matching `(origin, username)`
/// case-insensitively (ignoring a trailing slash on `origin`).
pub fn upsert_entry(entries: &mut Vec<VaultEntry>, origin: String, username: String, password: String) {
    let clean_origin = origin.trim().to_string();
    let clean_user = username.trim().to_string();
    if clean_origin.is_empty() || password.is_empty() {
        return;
    }
    let ok = origin_key(&clean_origin);
    let uk = clean_user.to_lowercase();
    let now = crate::store::now();
    if let Some(existing) = entries
        .iter_mut()
        .find(|e| origin_key(&e.origin) == ok && e.username.trim().to_lowercase() == uk)
    {
        existing.origin = clean_origin;
        existing.username = clean_user;
        existing.password = password;
        existing.updated_at = now;
    } else {
        entries.insert(
            0,
            VaultEntry {
                id: next_entry_id(now),
                origin: clean_origin,
                username: clean_user,
                password,
                updated_at: now,
            },
        );
    }
}

/// Merge logins parsed from a browser/password-manager CSV export into the vault.
/// Returns the number of entries added or updated.
pub fn merge_imported(entries: &mut Vec<VaultEntry>, logins: Vec<Login>) -> usize {
    let mut changed = 0usize;
    let now = crate::store::now();
    for login in logins {
        let clean_origin = login.site.trim().to_string();
        let clean_user = login.user.trim().to_string();
        if clean_origin.is_empty() || login.pass.is_empty() {
            continue;
        }
        let ok = origin_key(&clean_origin);
        let uk = clean_user.to_lowercase();
        if let Some(existing) = entries
            .iter_mut()
            .find(|e| origin_key(&e.origin) == ok && e.username.trim().to_lowercase() == uk)
        {
            if existing.password != login.pass {
                existing.password = login.pass;
                existing.updated_at = now;
                changed += 1;
            }
        } else {
            entries.insert(
                0,
                VaultEntry {
                    id: next_entry_id(now),
                    origin: clean_origin,
                    username: clean_user,
                    password: login.pass,
                    updated_at: now,
                },
            );
            changed += 1;
        }
    }
    changed
}

/// Copy text to the Windows clipboard via Win32 clipboard APIs.
pub fn copy_to_clipboard(hwnd: HWND, text: &str) -> bool {
    crate::set_clip(hwnd, text)
}

pub struct Login {
    /// Scheme, host, and port with a closing slash, for example `https://example.com/`.
    site: String,
    user: String,
    pass: String,
}

/// The rows of a CSV file (RFC 4180: fields may be quoted and may contain line breaks).
fn csv(text: &str) -> Vec<Vec<String>> {
    let (mut out, mut row, mut cell) = (vec![], vec![], String::new());
    let mut quoted = false;
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            _ if quoted => cell.push(c),
            '"' if cell.is_empty() => quoted = true,
            ',' => row.push(std::mem::take(&mut cell)),
            '\r' if it.peek() == Some(&'\n') => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                out.push(std::mem::take(&mut row));
            }
            _ => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        out.push(row);
    }
    out
}

/// The site a password belongs to. Only websites: entries for Android apps have no page to fill in.
fn site(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let port = match scheme.as_str() {
        "https" => ":443",
        "http" => ":80",
        _ => return None,
    };
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.to_ascii_lowercase();
    let host = host.strip_suffix(port).unwrap_or(&host);
    // The engine stores international names in their ASCII form, which is also how browsers export them.
    let ok = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || "-._:[]".contains(c));
    ok.then(|| format!("{scheme}://{host}/"))
}

/// Passwords in an exported file, and how many rows were skipped. None: not a password file.
pub fn read(raw: &[u8]) -> Option<(Vec<Login>, usize)> {
    let text = String::from_utf8_lossy(raw);
    let mut rows = csv(text.trim_start_matches('\u{FEFF}')).into_iter();
    let head: Vec<String> = rows.next()?.iter().map(|h| h.trim().to_ascii_lowercase()).collect();
    let col = |names: &[&str]| names.iter().find_map(|n| head.iter().position(|h| h == n));
    // Chrome, Edge, Brave, Opera, Firefox, Safari, Bitwarden, LastPass, 1Password, KeePassXC.
    let u = col(&["url", "login_uri", "website", "web site"])?;
    let n = col(&["username", "login_username", "user name", "login name"])?;
    let p = col(&["password", "login_password"])?;
    let mut seen = std::collections::HashSet::new();
    let (mut out, mut skipped) = (vec![], 0);
    for r in rows.filter(|r| r.iter().any(|c| !c.is_empty())) {
        let get = |i: usize| r.get(i).map_or("", |s| s.as_str());
        match site(get(u)) {
            Some(site) if !get(p).is_empty() => {
                if seen.insert((site.clone(), get(n).to_string())) {
                    out.push(Login { site, user: get(n).into(), pass: get(p).into() });
                }
            }
            _ => skipped += 1,
        }
    }
    Some((out, skipped))
}

/// AES-256-GCM in the engine's format: "v10", nonce, encrypted text, tag.
fn seal(key: &[u8], text: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Security::Cryptography::*;
    let mut nonce = [0u8; 12];
    let mut tag = [0u8; 16];
    let mut out = vec![0u8; text.len()];
    unsafe {
        BCryptGenRandom(None, &mut nonce, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok().ok()?;
        let mut k = BCRYPT_KEY_HANDLE::default();
        BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut k, None, key, 0).ok().ok()?;
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: 1,
            pbNonce: nonce.as_mut_ptr(),
            cbNonce: 12,
            pbTag: tag.as_mut_ptr(),
            cbTag: 16,
            ..Default::default()
        };
        let mut n = 0;
        let r = BCryptEncrypt(k, Some(text), Some(&info as *const _ as *const _), None, Some(&mut out), &mut n, BCRYPT_FLAGS(0));
        let _ = BCryptDestroyKey(k);
        r.ok().ok()?;
    }
    Some([b"v10".as_slice(), &nonce, &out, &tag].concat())
}

/// Add the passwords to the profile in `engine` (the `EBWebView` folder). A login that is already there keeps its
/// password. Returns how many were added; None when the store cannot be used.
pub fn add(engine: &Path, list: &[Login]) -> Option<usize> {
    let file = engine.join("Default").join("Login Data");
    let state: serde_json::Value = serde_json::from_slice(&std::fs::read(engine.join("Local State")).ok()?).ok()?;
    let key = crate::crx::unb64(state["os_crypt"]["encrypted_key"].as_str()?)?;
    let key = crate::store::unprotect(key.strip_prefix(b"DPAPI")?)?;
    if key.len() != 32 || !file.exists() {
        return None;
    }
    // Everything is passed as hexadecimal, so no text from the file can end up as part of the command.
    let hex = |b: &[u8]| b.iter().fold(String::from("x'"), |s, b| s + &format!("{b:02x}")) + "'";
    let count = || crate::shell::query(&file, "SELECT count(*) FROM logins", 1)?.first()?.first()?.parse::<usize>().ok();
    let before = count()?;
    let now = (crate::store::now() + 11_644_473_600) * 1_000_000; // microseconds since 1601
    for part in list.chunks(200) {
        let rows: Option<Vec<String>> = part
            .iter()
            .map(|l| Some(format!("({},{},{})", hex(l.site.as_bytes()), hex(l.user.as_bytes()), hex(&seal(&key, l.pass.as_bytes())?))))
            .collect();
        let sql = format!(
            "WITH v(s,u,p) AS (VALUES {}) INSERT OR IGNORE INTO logins (origin_url, action_url, username_element, \
             username_value, password_element, password_value, submit_element, signon_realm, date_created, \
             blacklisted_by_user, scheme, password_type, times_used, form_data, display_name, icon_url, \
             federation_url, skip_zero_click, generation_upload_status, possible_username_pairs, \
             date_password_modified) SELECT CAST(s AS TEXT), '', '', CAST(u AS TEXT), '', p, '', CAST(s AS TEXT), \
             {now}, 0, 0, 0, 0, x'', '', '', '', 0, 0, x'', {now} FROM v WHERE NOT EXISTS (SELECT 1 FROM logins l \
             WHERE l.signon_realm = CAST(s AS TEXT) AND l.username_value = CAST(u AS TEXT) AND l.blacklisted_by_user = 0)",
            rows?.join(",")
        );
        crate::shell::query(&file, &sql, 0)?;
    }
    count()?.checked_sub(before)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_exports() {
        let chrome = b"\xEF\xBB\xBFname,url,username,password,note\r\na,https://Contoh.test:443/login?x=1,budi,\"a,\"\"b\",\r\n\
            b,android://x@com.app/,budi,z,\r\nc,http://localhost:8080,,\"dua\nbaris\",\r\nd,https://contoh.test/lain,budi,ganda,\r\n";
        let (v, skipped) = read(chrome).unwrap();
        let got: Vec<_> = v.iter().map(|l| (l.site.as_str(), l.user.as_str(), l.pass.as_str())).collect();
        assert_eq!(got, [("https://contoh.test/", "budi", "a,\"b"), ("http://localhost:8080/", "", "dua\nbaris")]);
        assert_eq!(skipped, 1);
        assert_eq!(read(b"folder,login_uri,login_username,login_password\n,https://a.b,u,p").unwrap().0.len(), 1);
        assert!(read(b"<html></html>").is_none() && read(b"").is_none() && read(b"url,title\nhttps://a.b,x").is_none());
        assert_eq!(site("https://user:x@a.b/"), Some("https://a.b/".into()));
        assert_eq!(site("https://a'b.c/"), None);
    }

    #[test]
    fn seals_like_the_engine() {
        let a = seal(&[7; 32], b"rahasia").unwrap();
        assert!(a.starts_with(b"v10") && a.len() == 3 + 12 + 7 + 16);
        assert_ne!(a, seal(&[7; 32], b"rahasia").unwrap());
    }

    #[test]
    fn upsert_deduplicates_case_insensitive_origin_and_user() {
        let mut entries = Vec::new();
        upsert_entry(&mut entries, "https://Example.COM/".into(), "Alice".into(), "old-pass".into());
        assert_eq!(entries.len(), 1);
        let first_id = entries[0].id.clone();

        upsert_entry(&mut entries, "https://example.com".into(), "alice".into(), "new-pass".into());
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, first_id);
        assert_eq!(entries[0].password, "new-pass");

        upsert_entry(&mut entries, "https://example.com/".into(), "bob".into(), "bob-pass".into());
        assert_eq!(entries.len(), 2);
        assert_ne!(entries[0].id, entries[1].id);

        // Blank origin or password is ignored.
        upsert_entry(&mut entries, "   ".into(), "alice".into(), "x".into());
        upsert_entry(&mut entries, "https://a.test/".into(), "alice".into(), "".into());
        assert_eq!(entries.len(), 2);
    }

    #[test]
    fn merge_imported_counts_only_added_and_updated() {
        let mut entries = Vec::new();
        upsert_entry(&mut entries, "https://same.test/".into(), "u1".into(), "p1".into());
        upsert_entry(&mut entries, "https://change.test/".into(), "u2".into(), "old".into());

        let csv_bytes = b"url,username,password\n\
            https://same.test/,u1,p1\n\
            https://CHANGE.test/,U2,new\n\
            https://brand-new.test/,u3,p3\n";
        let (logins, skipped) = read(csv_bytes).unwrap();
        assert_eq!(skipped, 0);
        assert_eq!(merge_imported(&mut entries, logins), 2);
        assert_eq!(entries.len(), 3);
        assert!(entries.iter().any(|e| e.origin == "https://change.test/" && e.password == "new"));
        assert!(entries.iter().any(|e| e.origin == "https://brand-new.test/" && e.password == "p3"));
    }

    #[test]
    fn dpapi_vault_roundtrip_and_corrupt_fallback() {
        let dir = std::env::temp_dir().join(format!("browso-vault-test-{}", crate::store::now() + ENTRY_SEQ.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        let secret = "SuperSecretVaultPassword!987";
        let mut entries = Vec::new();
        upsert_entry(&mut entries, "https://vault.test/".into(), "admin".into(), secret.into());

        assert!(save_vault(&dir, &entries));
        let disk = std::fs::read(dir.join(VAULT_FILE)).unwrap();
        assert!(!disk.is_empty());
        // On-disk bytes must be DPAPI ciphertext, never plaintext JSON containing the password.
        assert!(!disk.windows(secret.len()).any(|w| w == secret.as_bytes()));
        assert!(!disk.starts_with(b"["));

        let loaded = load_vault(&dir);
        assert_eq!(loaded, entries);

        // Corrupt file falls back cleanly to an empty Vec without panicking.
        std::fs::write(dir.join(VAULT_FILE), b"not-a-valid-dpapi-blob").unwrap();
        assert!(load_vault(&dir).is_empty());

        // Missing file also returns empty Vec.
        let _ = std::fs::remove_dir_all(&dir);
        assert!(load_vault(&dir).is_empty());
    }
}
