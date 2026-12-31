use std::fs;
use std::io;
#[cfg(any(has_embedded_payload, test))]
use std::path::Component;
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "Browso";
pub const APP_PUBLISHER: &str = "Browso";
pub const UNINSTALL_REG_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Browso";

pub fn default_install_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            return PathBuf::from(local).join("Programs").join(APP_NAME);
        }
    }
    std::env::temp_dir().join("BrowsoInstall")
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("BROWSO_DATA") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            return PathBuf::from(local).join(APP_NAME);
        }
    }
    std::env::temp_dir().join(APP_NAME)
}

/// Validates a relative asset path, rejecting absolute paths and `..` traversal.
#[cfg(any(has_embedded_payload, test))]
pub fn safe_relative_asset_path(rel: &str) -> io::Result<PathBuf> {
    let normalized = rel.replace('\\', "/");
    let p = Path::new(&normalized);
    let mut clean = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("unsafe asset path rejected: {rel}"),
                ));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("empty asset path rejected: {rel}"),
        ));
    }
    Ok(clean)
}

fn atomic_write_file(target: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let backup = target.with_extension("browso_old");
    let staged = target.with_extension("browso_new");

    fs::write(&staged, bytes)?;
    let had_prev = target.exists();
    if had_prev {
        let _ = fs::remove_file(&backup);
        fs::rename(target, &backup)?;
    }
    match fs::rename(&staged, target) {
        Ok(()) => {
            if had_prev {
                let _ = fs::remove_file(&backup);
            }
            Ok(())
        }
        Err(e) => {
            if had_prev && backup.exists() {
                let _ = fs::rename(&backup, target);
            }
            let _ = fs::remove_file(&staged);
            Err(e)
        }
    }
}

/// Atomically swaps `Browso.exe` with `.old` backup and automatic rollback on failure.
pub fn atomic_update_binary(install_dir: &Path, new_binary_bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(install_dir)?;
    let target = install_dir.join("Browso.exe");
    atomic_write_file(&target, new_binary_bytes)
}

/// Safely extracts embedded assets into `<install_dir>/assets/<rel>`.
#[cfg(any(has_embedded_payload, test))]
pub fn write_assets(install_dir: &Path, assets: &[(&str, &[u8])]) -> io::Result<()> {
    if assets.is_empty() {
        return Ok(());
    }
    let assets_root = install_dir.join("assets");
    for (rel, bytes) in assets {
        let safe_rel = safe_relative_asset_path(rel)?;
        let dest = assets_root.join(safe_rel);
        atomic_write_file(&dest, bytes)?;
    }
    Ok(())
}

/// Copies a sibling `assets/` directory into `<install_dir>/assets/` if present.
pub fn copy_assets_dir(src_assets_dir: &Path, install_dir: &Path) -> io::Result<()> {
    if !src_assets_dir.is_dir() {
        return Ok(());
    }
    let dst_root = install_dir.join("assets");
    if paths_equal(src_assets_dir, &dst_root) {
        return Ok(());
    }
    copy_dir_recursive(src_assets_dir, &dst_root)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else if src_path.is_file() {
            let bytes = fs::read(&src_path)?;
            atomic_write_file(&dst_path, &bytes)?;
        }
    }
    Ok(())
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}

/// Copies the currently running setup binary into `<install_dir>/uninstall.exe`
/// so Windows Settings -> Apps -> Installed apps can invoke it after the download is deleted.
pub fn copy_self_as_uninstaller(install_dir: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(install_dir)?;
    let target = install_dir.join("uninstall.exe");
    let current = std::env::current_exe()?;
    if !paths_equal(&current, &target) {
        let bytes = fs::read(&current)?;
        atomic_write_file(&target, &bytes)?;
    }
    Ok(target)
}

pub fn build_uninstall_command(
    uninstaller_exe: &Path,
    install_dir: &Path,
    silent: bool,
) -> String {
    let base = format!(
        "\"{}\" --uninstall --dir=\"{}\"",
        uninstaller_exe.display(),
        install_dir.display()
    );
    if silent {
        format!("{base} --silent")
    } else {
        base
    }
}

pub fn remove_installed_files(install_dir: &Path) -> io::Result<()> {
    let target = install_dir.join("Browso.exe");
    if target.exists() {
        fs::remove_file(target)?;
    }
    let assets_dir = install_dir.join("assets");
    if assets_dir.is_dir() {
        let _ = fs::remove_dir_all(&assets_dir);
    }
    let uninst = install_dir.join("uninstall.exe");
    if uninst.exists() {
        let running_from_target = std::env::current_exe()
            .ok()
            .map(|p| paths_equal(&p, &uninst))
            .unwrap_or(false);
        if !running_from_target {
            let _ = fs::remove_file(&uninst);
        }
    }
    // Remove install dir if it is already empty.
    let _ = fs::remove_dir(install_dir);
    Ok(())
}

#[cfg(test)]
pub fn uninstall(install_dir: &Path) -> io::Result<()> {
    remove_installed_files(install_dir)
}

#[cfg(target_os = "windows")]
pub mod win {
    use super::*;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use windows::core::{w, HSTRING, Interface, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE,
        REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
    };
    use windows::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, SHGetKnownFolderPath, ShellLink,
        KF_FLAG_DEFAULT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const WV2_CLIENT_KEY_X64: &str =
        r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    const WV2_CLIENT_KEY_NATIVE: &str =
        r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

    fn reg_set_sz(hkey: HKEY, name: &str, value: &str) -> Result<(), String> {
        let name_h = HSTRING::from(name);
        let wide: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = unsafe {
            std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2)
        };
        let status = unsafe { RegSetValueExW(hkey, &name_h, None, REG_SZ, Some(bytes)) };
        if status.0 != 0 {
            return Err(format!("RegSetValueExW({name}) failed: {}", status.0));
        }
        Ok(())
    }

    fn reg_set_dword(hkey: HKEY, name: &str, value: u32) -> Result<(), String> {
        let name_h = HSTRING::from(name);
        let bytes = value.to_ne_bytes();
        let status = unsafe { RegSetValueExW(hkey, &name_h, None, REG_DWORD, Some(&bytes)) };
        if status.0 != 0 {
            return Err(format!("RegSetValueExW({name}) failed: {}", status.0));
        }
        Ok(())
    }

    pub fn register_uninstall_entry(
        install_dir: &Path,
        version: &str,
        uninstaller_exe: &Path,
        estimated_size_kb: u32,
    ) -> Result<(), String> {
        let subkey = HSTRING::from(UNINSTALL_REG_SUBKEY);
        let mut hkey = HKEY::default();
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                &subkey,
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
        };
        if status.0 != 0 {
            return Err(format!("RegCreateKeyExW failed with code {}", status.0));
        }

        let display_icon = format!("{},0", install_dir.join("Browso.exe").display());
        let uninstall_cmd = build_uninstall_command(uninstaller_exe, install_dir, false);
        let quiet_cmd = build_uninstall_command(uninstaller_exe, install_dir, true);

        let result = (|| -> Result<(), String> {
            reg_set_sz(hkey, "DisplayName", APP_NAME)?;
            reg_set_sz(hkey, "DisplayVersion", version)?;
            reg_set_sz(hkey, "Publisher", APP_PUBLISHER)?;
            reg_set_sz(hkey, "InstallLocation", &install_dir.to_string_lossy())?;
            reg_set_sz(hkey, "DisplayIcon", &display_icon)?;
            reg_set_sz(hkey, "UninstallString", &uninstall_cmd)?;
            reg_set_sz(hkey, "QuietUninstallString", &quiet_cmd)?;
            reg_set_dword(hkey, "EstimatedSize", estimated_size_kb)?;
            reg_set_dword(hkey, "NoModify", 1)?;
            reg_set_dword(hkey, "NoRepair", 1)?;
            Ok(())
        })();

        unsafe {
            let _ = RegCloseKey(hkey);
        }
        result
    }

    pub fn remove_uninstall_entry() -> Result<(), String> {
        let subkey = HSTRING::from(UNINSTALL_REG_SUBKEY);
        let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &subkey) };
        // ERROR_SUCCESS (0) or ERROR_FILE_NOT_FOUND (2) are both clean outcomes.
        if status.0 == 0 || status.0 == 2 {
            Ok(())
        } else {
            Err(format!("RegDeleteTreeW failed with code {}", status.0))
        }
    }

    fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
        unsafe {
            let ptr = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let mut len = 0usize;
            while *ptr.0.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr.0, len);
            let path = PathBuf::from(OsString::from_wide(slice));
            CoTaskMemFree(Some(ptr.0 as *const core::ffi::c_void));
            Some(path)
        }
    }

    fn shortcut_paths() -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Some(programs) = known_folder(&FOLDERID_Programs) {
            out.push(programs.join("Browso.lnk"));
        } else if let Ok(appdata) = std::env::var("APPDATA") {
            out.push(
                PathBuf::from(appdata)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs")
                    .join("Browso.lnk"),
            );
        }
        if let Some(desktop) = known_folder(&FOLDERID_Desktop) {
            out.push(desktop.join("Browso.lnk"));
        } else if let Ok(profile) = std::env::var("USERPROFILE") {
            out.push(PathBuf::from(profile).join("Desktop").join("Browso.lnk"));
        }
        out
    }

    fn create_shortcut(
        lnk_path: &Path,
        target_exe: &Path,
        working_dir: &Path,
        description: &str,
    ) -> Result<(), String> {
        if let Some(parent) = lnk_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let target_h = HSTRING::from(target_exe.as_os_str());
        let dir_h = HSTRING::from(working_dir.as_os_str());
        let desc_h = HSTRING::from(description);
        let lnk_h = HSTRING::from(lnk_path.as_os_str());

        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance(ShellLink) failed: {e}"))?;
            link.SetPath(&target_h)
                .map_err(|e| format!("SetPath failed: {e}"))?;
            link.SetWorkingDirectory(&dir_h)
                .map_err(|e| format!("SetWorkingDirectory failed: {e}"))?;
            link.SetDescription(&desc_h)
                .map_err(|e| format!("SetDescription failed: {e}"))?;
            link.SetIconLocation(&target_h, 0)
                .map_err(|e| format!("SetIconLocation failed: {e}"))?;

            let persist: IPersistFile = link
                .cast()
                .map_err(|e| format!("cast(IPersistFile) failed: {e}"))?;
            persist
                .Save(PCWSTR(lnk_h.as_ptr()), true)
                .map_err(|e| format!("IPersistFile::Save failed: {e}"))?;
        }
        Ok(())
    }

    pub fn create_default_shortcuts(install_dir: &Path) -> Result<(), String> {
        let exe = install_dir.join("Browso.exe");
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut first_err = None;
        for lnk in shortcut_paths() {
            if let Err(e) = create_shortcut(&lnk, &exe, install_dir, "Browso Browser & Media Player")
            {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
        unsafe {
            CoUninitialize();
        }
        match first_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    pub fn remove_default_shortcuts() {
        for lnk in shortcut_paths() {
            if lnk.exists() {
                let _ = fs::remove_file(lnk);
            }
        }
    }

    fn key_has_non_empty_pv(root: HKEY, subkey: &str) -> bool {
        let subkey_h = HSTRING::from(subkey);
        let mut hkey = HKEY::default();
        let status = unsafe { RegOpenKeyExW(root, &subkey_h, None, KEY_READ, &mut hkey) };
        if status.0 != 0 {
            return false;
        }
        let mut buf = [0u16; 128];
        let mut byte_len = (buf.len() * 2) as u32;
        let mut vtype = REG_VALUE_TYPE::default();
        let q = unsafe {
            RegQueryValueExW(
                hkey,
                w!("pv"),
                None,
                Some(&mut vtype),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut byte_len),
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if q.0 != 0 || byte_len < 4 {
            return false;
        }
        let chars = (byte_len as usize) / 2;
        let val = String::from_utf16_lossy(&buf[..chars])
            .trim_end_matches('\0')
            .trim()
            .to_string();
        !val.is_empty() && val != "0.0.0.0"
    }

    pub fn check_webview2_installed() -> bool {
        key_has_non_empty_pv(HKEY_LOCAL_MACHINE, WV2_CLIENT_KEY_X64)
            || key_has_non_empty_pv(HKEY_LOCAL_MACHINE, WV2_CLIENT_KEY_NATIVE)
            || key_has_non_empty_pv(HKEY_CURRENT_USER, WV2_CLIENT_KEY_NATIVE)
    }

    /// Schedules deletion of the running `uninstall.exe` and its parent dir after exit.
    pub fn schedule_self_delete_if_inside(install_dir: &Path) {
        let Ok(current) = std::env::current_exe() else {
            return;
        };
        let uninst = install_dir.join("uninstall.exe");
        if !paths_equal(&current, &uninst) {
            return;
        }
        let cmd = format!(
            "/C \"ping 127.0.0.1 -n 2 > nul & del /F /Q \"{}\" & rmdir \"{}\"\"",
            uninst.display(),
            install_dir.display()
        );
        let _ = Command::new("cmd.exe")
            .raw_arg(cmd)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }

    #[allow(dead_code)]
    pub fn ask_yes_no(title: &str, body: &str) -> bool {
        let t = HSTRING::from(title);
        let b = HSTRING::from(body);
        unsafe { MessageBoxW(None, &b, &t, MB_YESNO | MB_ICONQUESTION) == IDYES }
    }

    #[allow(dead_code)]
    pub fn show_info(title: &str, body: &str) {
        let t = HSTRING::from(title);
        let b = HSTRING::from(body);
        unsafe {
            let _ = MessageBoxW(None, &b, &t, MB_OK | MB_ICONINFORMATION);
        }
    }

    #[allow(dead_code)]
    pub fn show_error(title: &str, body: &str) {
        let t = HSTRING::from(title);
        let b = HSTRING::from(body);
        unsafe {
            let _ = MessageBoxW(None, &b, &t, MB_OK | MB_ICONERROR);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_update_replaces_binary_cleanly() {
        let dir = std::env::temp_dir().join(format!("browso_setup_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        atomic_update_binary(&dir, b"v1").unwrap();
        assert_eq!(fs::read(dir.join("Browso.exe")).unwrap(), b"v1");
        atomic_update_binary(&dir, b"v2").unwrap();
        assert_eq!(fs::read(dir.join("Browso.exe")).unwrap(), b"v2");
        assert!(!dir.join("Browso.exe.browso_old").exists());
        uninstall(&dir).unwrap();
        assert!(!dir.join("Browso.exe").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_assets_blocks_traversal_and_extracts_nested_files() {
        let dir = std::env::temp_dir().join(format!("browso_assets_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(write_assets(&dir, &[("../escape.txt", b"bad")]).is_err());
        assert!(write_assets(&dir, &[("/abs/escape.txt", b"bad")]).is_err());
        write_assets(
            &dir,
            &[
                ("lang.txt", b"ok=1"),
                ("filters/baseline.txt", b"||ads.example^"),
            ],
        )
        .unwrap();
        assert_eq!(fs::read(dir.join("assets").join("lang.txt")).unwrap(), b"ok=1");
        assert_eq!(
            fs::read(dir.join("assets").join("filters").join("baseline.txt")).unwrap(),
            b"||ads.example^"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn builds_uninstall_command_with_custom_dir() {
        let cmd = build_uninstall_command(
            Path::new(r"C:\Apps\Browso\uninstall.exe"),
            Path::new(r"C:\Apps\Browso"),
            true,
        );
        assert_eq!(
            cmd,
            r#""C:\Apps\Browso\uninstall.exe" --uninstall --dir="C:\Apps\Browso" --silent"#
        );
    }
}
