#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
mod gui;
mod work;

use std::path::PathBuf;
use std::process::ExitCode;

#[cfg(has_embedded_payload)]
mod payload {
    include!(concat!(env!("OUT_DIR"), "/embedded_payload.rs"));
}

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Eq)]
enum SetupMode {
    Install { source: Option<PathBuf> },
    Update { source: Option<PathBuf> },
    Uninstall,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SetupArgs {
    mode: SetupMode,
    install_dir: PathBuf,
    silent: bool,
    interactive: bool,
    remove_data: bool,
    no_shortcuts: bool,
    no_registry: bool,
}

impl SetupArgs {
    fn parse<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let collected: Vec<String> = args.into_iter().map(Into::into).collect();
        let mut mode = SetupMode::Install { source: None };
        let mut install_dir = work::default_install_dir();
        let mut silent = false;
        let mut remove_data = false;
        let mut no_shortcuts = false;
        let mut no_registry = false;

        for raw in &collected {
            if raw == "--silent" || raw == "-s" || raw == "/S" {
                silent = true;
            } else if raw == "--uninstall" {
                mode = SetupMode::Uninstall;
            } else if raw == "--remove-data" {
                remove_data = true;
            } else if raw == "--no-shortcuts" {
                no_shortcuts = true;
            } else if raw == "--no-registry" {
                no_registry = true;
            } else if raw == "--install" {
                mode = SetupMode::Install { source: None };
            } else if raw == "--update" {
                mode = SetupMode::Update { source: None };
            } else if let Some(src) = raw.strip_prefix("--update=") {
                mode = SetupMode::Update { source: Some(PathBuf::from(src)) };
            } else if let Some(src) = raw.strip_prefix("--install=") {
                mode = SetupMode::Install { source: Some(PathBuf::from(src)) };
            } else if let Some(dir) = raw.strip_prefix("--dir=") {
                let trimmed = dir.trim().trim_matches('"');
                if !trimmed.is_empty() {
                    install_dir = PathBuf::from(trimmed);
                }
            }
        }

        let interactive = !silent
            && (collected.is_empty()
                || (matches!(mode, SetupMode::Uninstall)
                    && collected.iter().all(|a| a == "--uninstall" || a.starts_with("--dir="))));

        Self {
            mode,
            install_dir,
            silent,
            interactive,
            remove_data,
            no_shortcuts,
            no_registry,
        }
    }
}

enum ResolvedPayload {
    #[cfg(has_embedded_payload)]
    Embedded,
    ExternalFile(PathBuf),
}

fn resolve_payload(explicit: Option<PathBuf>) -> Result<ResolvedPayload, String> {
    if let Some(p) = explicit {
        if p.exists() {
            return Ok(ResolvedPayload::ExternalFile(p));
        }
        return Err(format!("specified Browso binary not found: {}", p.display()));
    }

    #[cfg(has_embedded_payload)]
    {
        return Ok(ResolvedPayload::Embedded);
    }

    #[cfg(not(has_embedded_payload))]
    {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        let sibling = exe_dir.join("Browso.exe");
        if sibling.exists() {
            return Ok(ResolvedPayload::ExternalFile(sibling));
        }
        Err(format!(
            "Browso.exe is not embedded and was not found next to setup binary ({}); pass --install=<path> or --update=<path>",
            sibling.display()
        ))
    }
}

pub fn execute_install(
    install_dir: &std::path::Path,
    explicit_source: Option<PathBuf>,
    no_shortcuts: bool,
    no_registry: bool,
) -> Result<String, String> {
    let resolved = resolve_payload(explicit_source)?;
    let total_bytes: u64 = match resolved {
        #[cfg(has_embedded_payload)]
        ResolvedPayload::Embedded => {
            work::atomic_update_binary(install_dir, payload::EMBEDDED_EXE).map_err(|e| {
                format!("atomic binary swap failed in {}: {e}", install_dir.display())
            })?;
            work::write_assets(install_dir, payload::EMBEDDED_ASSETS)
                .map_err(|e| format!("asset extraction failed: {e}"))?;
            let assets_len: u64 = payload::EMBEDDED_ASSETS.iter().map(|(_, b)| b.len() as u64).sum();
            payload::EMBEDDED_EXE.len() as u64 + assets_len
        }
        ResolvedPayload::ExternalFile(src) => {
            let bytes = std::fs::read(&src)
                .map_err(|e| format!("failed to read {}: {e}", src.display()))?;
            work::atomic_update_binary(install_dir, &bytes).map_err(|e| {
                format!("atomic binary swap failed in {}: {e}", install_dir.display())
            })?;
            if let Some(parent) = src.parent() {
                let _ = work::copy_assets_dir(&parent.join("assets"), install_dir);
            }
            bytes.len() as u64
        }
    };

    let uninstaller_exe = work::copy_self_as_uninstaller(install_dir)
        .unwrap_or_else(|_| std::env::current_exe().unwrap_or_default());
    let uninst_bytes = std::fs::metadata(&uninstaller_exe).map(|m| m.len()).unwrap_or(0);
    let estimated_kb = ((total_bytes.saturating_add(uninst_bytes)) / 1024).max(1) as u32;

    #[cfg(target_os = "windows")]
    if !no_shortcuts {
        let _ = work::win::create_default_shortcuts(install_dir);
    }
    #[cfg(target_os = "windows")]
    if !no_registry {
        work::win::register_uninstall_entry(install_dir, APP_VERSION, &uninstaller_exe, estimated_kb)?;
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (no_shortcuts, no_registry, estimated_kb);

    let mut msg = format!("Browso {APP_VERSION} installed to:\n{}", install_dir.display());
    #[cfg(target_os = "windows")]
    if !work::win::check_webview2_installed() {
        msg.push_str("\n\nNote: Microsoft WebView2 Evergreen Runtime was not detected.");
    }
    Ok(msg)
}

pub fn execute_uninstall(
    install_dir: &std::path::Path,
    no_shortcuts: bool,
    no_registry: bool,
    remove_data: bool,
) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    if !no_shortcuts {
        work::win::remove_default_shortcuts();
    }
    #[cfg(target_os = "windows")]
    if !no_registry {
        let _ = work::win::remove_uninstall_entry();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (no_shortcuts, no_registry);

    work::remove_installed_files(install_dir)
        .map_err(|e| format!("uninstall failed in {}: {e}", install_dir.display()))?;

    if remove_data {
        let data_dir = work::default_data_dir();
        if data_dir.is_dir() {
            let _ = std::fs::remove_dir_all(&data_dir);
        }
    }

    #[cfg(target_os = "windows")]
    work::win::schedule_self_delete_if_inside(install_dir);

    Ok(format!("Browso was uninstalled from:\n{}", install_dir.display()))
}

fn run(args: SetupArgs) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    if args.interactive {
        let gui_mode = match &args.mode {
            SetupMode::Uninstall => gui::GuiMode::Uninstall,
            SetupMode::Install { .. } | SetupMode::Update { .. } => {
                if args.install_dir.join("Browso.exe").exists() {
                    gui::GuiMode::Update
                } else {
                    gui::GuiMode::Install
                }
            }
        };
        let explicit = match args.mode {
            SetupMode::Install { source } | SetupMode::Update { source } => source,
            SetupMode::Uninstall => None,
        };
        return gui::run_gui(gui_mode, args.install_dir, explicit, args.no_registry);
    }

    match args.mode {
        SetupMode::Uninstall => {
            execute_uninstall(&args.install_dir, args.no_shortcuts, args.no_registry, args.remove_data)
        }
        SetupMode::Install { source } | SetupMode::Update { source } => {
            execute_install(&args.install_dir, source, args.no_shortcuts, args.no_registry)
        }
    }
}

fn main() -> ExitCode {
    let args = SetupArgs::parse(std::env::args().skip(1));
    match run(args) {
        Ok(msg) => {
            println!("{msg}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("browso-setup error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_install_update_uninstall_and_silent_flags() {
        let u = SetupArgs::parse(["--uninstall", "--dir=/tmp/b", "--silent", "--remove-data"]);
        assert_eq!(u.mode, SetupMode::Uninstall);
        assert_eq!(u.install_dir, PathBuf::from("/tmp/b"));
        assert!(u.silent);
        assert!(!u.interactive);
        assert!(u.remove_data);

        let up = SetupArgs::parse(["--update=/tmp/Browso.exe", "--dir=/tmp/b"]);
        assert_eq!(
            up.mode,
            SetupMode::Update { source: Some(PathBuf::from("/tmp/Browso.exe")) }
        );

        let dbl = SetupArgs::parse(Vec::<String>::new());
        assert!(dbl.interactive);
        assert!(!dbl.silent);
    }

    #[test]
    fn end_to_end_install_and_uninstall_via_run() {
        let root = std::env::temp_dir().join(format!("browso_setup_cli_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("assets")).unwrap();
        let src = root.join("Browso.exe");
        let target_dir = root.join("installed");
        std::fs::write(&src, b"PE_BINARY_PAYLOAD").unwrap();
        std::fs::write(root.join("assets").join("lang.txt"), b"hello=1").unwrap();

        run(SetupArgs {
            mode: SetupMode::Install { source: Some(src.clone()) },
            install_dir: target_dir.clone(),
            silent: true,
            interactive: false,
            remove_data: false,
            no_shortcuts: true,
            no_registry: true,
        })
        .unwrap();
        assert_eq!(std::fs::read(target_dir.join("Browso.exe")).unwrap(), b"PE_BINARY_PAYLOAD");
        assert_eq!(std::fs::read(target_dir.join("assets").join("lang.txt")).unwrap(), b"hello=1");
        assert!(target_dir.join("uninstall.exe").exists());

        run(SetupArgs {
            mode: SetupMode::Uninstall,
            install_dir: target_dir.clone(),
            silent: true,
            interactive: false,
            remove_data: false,
            no_shortcuts: true,
            no_registry: true,
        })
        .unwrap();
        assert!(!target_dir.join("Browso.exe").exists());
        assert!(!target_dir.join("assets").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
