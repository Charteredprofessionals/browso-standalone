use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const FORBIDDEN_FILES: &[&str] = &["google.json", ".env", ".env.local", "client_secret.json"];
/// Files already compiled directly into Browso.exe via `include_bytes!` / `include_str!`
/// (or build-time-only sources already packed inside `notes.zip`). Skipping them avoids
/// double-embedding ~4.8 MB inside Browso-Setup.exe.
const EMBEDDED_IN_EXE: &[&str] = &[
    "blocker.zip",
    "notes.zip",
    "notes/browso-notes.js",
    "ekstensi.js",
    "skrip.js",
    "kode.js",
    "lang.txt",
];

fn is_already_in_exe(rel_posix: &str) -> bool {
    EMBEDDED_IN_EXE.contains(&rel_posix) || rel_posix.starts_with("player/")
}

fn collect_assets(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        if path.is_dir() {
            collect_assets(base, &path, out);
        } else if path.is_file() {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if FORBIDDEN_FILES.contains(&name.as_str()) {
                panic!("SECRET HYGIENE FAILURE: forbidden file in assets: {}", path.display());
            }
            if let Ok(rel) = path.strip_prefix(base) {
                let rel_posix = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                if is_already_in_exe(&rel_posix) {
                    continue;
                }
                println!("cargo:rerun-if-changed={}", path.display());
                out.push((rel_posix, path));
            }
        }
    }
}

fn rust_str(s: &str) -> String {
    format!("{s:?}")
}

fn generate_embedded_payload() {
    println!("cargo::rustc-check-cfg=cfg(has_embedded_payload)");
    println!("cargo:rerun-if-env-changed=BROWSO_EMBED_EXE");
    println!("cargo:rerun-if-env-changed=BROWSO_EMBED_ASSETS");

    let exe_env = match env::var("BROWSO_EMBED_EXE") {
        Ok(v) if !v.trim().is_empty() => v,
        _ => return,
    };

    let exe_path = PathBuf::from(exe_env.trim());
    let exe_path = fs::canonicalize(&exe_path).unwrap_or_else(|e| {
        panic!("BROWSO_EMBED_EXE does not exist or is unreadable ({}): {e}", exe_path.display())
    });
    if !exe_path.is_file() {
        panic!("BROWSO_EMBED_EXE is not a file: {}", exe_path.display());
    }
    println!("cargo:rerun-if-changed={}", exe_path.display());

    let mut assets = Vec::new();
    if let Ok(assets_env) = env::var("BROWSO_EMBED_ASSETS") {
        let trimmed = assets_env.trim();
        if !trimmed.is_empty() {
            let assets_dir = PathBuf::from(trimmed);
            if assets_dir.is_dir() {
                let canon = fs::canonicalize(&assets_dir).unwrap_or(assets_dir);
                collect_assets(&canon, &canon, &mut assets);
            }
        }
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let dest = out_dir.join("embedded_payload.rs");

    let mut code = String::new();
    code.push_str(&format!(
        "pub const EMBEDDED_EXE: &[u8] = include_bytes!({});\n",
        rust_str(&exe_path.to_string_lossy())
    ));
    code.push_str("pub const EMBEDDED_ASSETS: &[(&str, &[u8])] = &[\n");
    for (rel, full) in &assets {
        code.push_str(&format!(
            "    ({}, include_bytes!({})),\n",
            rust_str(rel),
            rust_str(&full.to_string_lossy())
        ));
    }
    code.push_str("];\n");

    fs::write(&dest, code).expect("failed to write embedded_payload.rs");
    println!("cargo:rustc-cfg=has_embedded_payload");
}

fn main() {
    generate_embedded_payload();

    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        let pkg_ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.0".into());
        res.set("ProductName", "Browso Setup")
            .set("FileDescription", "Browso Self-Contained Per-User Installer")
            .set("ProductVersion", &pkg_ver)
            .set("FileVersion", &format!("{pkg_ver}.0"))
            .set("InternalName", "Browso-Setup.exe")
            .set("OriginalFilename", "Browso-Setup.exe");
        let ico = std::path::Path::new("../assets/browso.ico");
        if ico.exists() {
            res.set_icon(ico.to_string_lossy().as_ref());
            println!("cargo:rerun-if-changed=../assets/browso.ico");
        }
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource skipped: {e}");
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
}
