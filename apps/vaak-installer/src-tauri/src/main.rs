#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::fs;
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

/// Embedded offline payload archive (populated at build time via VAAK_PAYLOAD_ZIP).
static PAYLOAD_ZIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.zip"));

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallEnv {
    mode: String,
    version: String,
    install_dir: String,
    already_installed: bool,
    wsl_detected: bool,
    has_bridge_payload: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallProgressEvent {
    step: usize,
    pct: u8,
    label: String,
}

fn app_version() -> String {
    option_env!("VAAK_VERSION")
        .filter(|v| !v.is_empty())
        .unwrap_or(env!("CARGO_PKG_VERSION"))
        .trim_start_matches('v')
        .to_string()
}

fn is_uninstall_mode() -> bool {
    env::args().any(|a| a.eq_ignore_ascii_case("--uninstall") || a.eq_ignore_ascii_case("/uninstall"))
}

#[cfg(any(windows, test))]
fn parse_reg_sz_value(stdout: &str, value_name: &str) -> Option<String> {
    let needle = value_name.to_ascii_lowercase();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if !trimmed.to_ascii_lowercase().starts_with(&needle) {
            continue;
        }
        let rest = trimmed[needle.len()..].trim_start();
        if let Some(after_type) = rest
            .strip_prefix("REG_SZ")
            .or_else(|| rest.strip_prefix("REG_EXPAND_SZ"))
        {
            let val = after_type.trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

#[cfg(windows)]
fn read_registered_install_dir() -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    let out = Command::new("reg")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\vaak",
            "/v",
            "InstallLocation",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let val = parse_reg_sz_value(&stdout, "InstallLocation")?;
    Some(PathBuf::from(val))
}

#[cfg(not(windows))]
fn read_registered_install_dir() -> Option<PathBuf> {
    None
}

fn default_install_dir() -> PathBuf {
    if is_uninstall_mode() {
        if let Ok(exe) = env::current_exe() {
            if let Some(parent) = exe.parent() {
                if parent.join("vaak.exe").exists() || parent.join("vaak-settings.exe").exists() {
                    return parent.to_path_buf();
                }
            }
        }
    }
    if let Some(reg_dir) = read_registered_install_dir() {
        return reg_dir;
    }
    if let Ok(local) = env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("vaak");
    }
    if let Ok(home) = env::var("USERPROFILE").or_else(|_| env::var("HOME")) {
        return PathBuf::from(home).join("AppData").join("Local").join("vaak");
    }
    PathBuf::from(r"C:\vaak")
}

fn detect_wsl2() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = Command::new("wsl.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["--list", "--quiet"])
            .output();
        match out {
            Ok(o) if o.status.success() => {
                // `wsl.exe --list --quiet` writes UTF-16LE on Windows; strip NUL bytes to check for a distro name.
                let cleaned: String = o
                    .stdout
                    .iter()
                    .copied()
                    .filter(|&b| b != 0)
                    .map(|b| b as char)
                    .collect();
                !cleaned.trim().is_empty()
            }
            _ => false,
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn payload_has_bridge() -> bool {
    if PAYLOAD_ZIP.is_empty() {
        return false;
    }
    let Ok(mut archive) = zip::ZipArchive::new(Cursor::new(PAYLOAD_ZIP)) else {
        return false;
    };
    let ok = archive.by_name("wsl/vaak-bridge").is_ok();
    ok
}

fn emit_progress(app: &AppHandle, step: usize, pct: u8, label: &str) {
    let _ = app.emit(
        "vaak:install-progress",
        InstallProgressEvent {
            step,
            pct,
            label: label.to_string(),
        },
    );
}

#[cfg(windows)]
fn kill_running_vaak() {
    use std::os::windows::process::CommandExt;
    for proc_name in [
        "vaak.exe",
        "vaak-settings.exe",
        "vaak-stt-onnx.exe",
        "whisper-server.exe",
        "llama-server.exe",
    ] {
        let _ = Command::new("taskkill")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["/F", "/IM", proc_name])
            .output();
    }
    std::thread::sleep(std::time::Duration::from_millis(450));
}

#[cfg(not(windows))]
fn kill_running_vaak() {}

#[cfg(windows)]
fn run_reg(args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let out = Command::new("reg")
        .creation_flags(CREATE_NO_WINDOW)
        .args(args)
        .output()
        .map_err(|e| format!("Failed invoking reg.exe: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Registry update failed: {}", err.trim()));
    }
    Ok(())
}

#[cfg(windows)]
fn create_start_menu_shortcuts(install_dir: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let appdata = env::var("APPDATA").map_err(|_| "APPDATA environment variable not set".to_string())?;
    let menu_dir = PathBuf::from(appdata)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("vaak");
    fs::create_dir_all(&menu_dir).map_err(|e| format!("Failed creating Start Menu folder: {e}"))?;

    let settings_exe = install_dir.join("vaak-settings.exe");
    let daemon_exe = install_dir.join("vaak.exe");
    let lnk_main = menu_dir.join("vaak.lnk");
    let lnk_daemon = menu_dir.join("vaak Daemon.lnk");

    let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s1 = $ws.CreateShortcut('{lnk1}'); \
         $s1.TargetPath = '{t1}'; \
         $s1.WorkingDirectory = '{wd}'; \
         $s1.IconLocation = '{t1},0'; \
         $s1.Description = 'vaak - Private Voice Dictation'; \
         $s1.Save(); \
         $s2 = $ws.CreateShortcut('{lnk2}'); \
         $s2.TargetPath = '{t2}'; \
         $s2.Arguments = 'run'; \
         $s2.WorkingDirectory = '{wd}'; \
         $s2.IconLocation = '{t1},0'; \
         $s2.Description = 'Start vaak dictation daemon'; \
         $s2.Save();",
        lnk1 = esc(&lnk_main),
        t1 = esc(&settings_exe),
        lnk2 = esc(&lnk_daemon),
        t2 = esc(&daemon_exe),
        wd = esc(install_dir),
    );

    let out = Command::new("powershell.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .output()
        .map_err(|e| format!("Failed launching PowerShell for shortcuts: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Failed creating Start Menu shortcuts: {}", err.trim()));
    }
    Ok(())
}

#[cfg(windows)]
fn register_uninstall_and_autostart(install_dir: &Path, autostart: bool) -> Result<(), String> {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\vaak";
    let version = app_version();
    let dir_str = install_dir.to_string_lossy().to_string();
    let icon_str = install_dir.join("vaak-settings.exe").to_string_lossy().to_string();
    let uninst_str = format!(
        "\"{}\" --uninstall",
        install_dir.join("vaak-uninstall.exe").display()
    );

    run_reg(&["add", key, "/v", "DisplayName", "/t", "REG_SZ", "/d", "vaak", "/f"])?;
    run_reg(&["add", key, "/v", "DisplayVersion", "/t", "REG_SZ", "/d", &version, "/f"])?;
    run_reg(&["add", key, "/v", "Publisher", "/t", "REG_SZ", "/d", "vaak", "/f"])?;
    run_reg(&["add", key, "/v", "InstallLocation", "/t", "REG_SZ", "/d", &dir_str, "/f"])?;
    run_reg(&["add", key, "/v", "DisplayIcon", "/t", "REG_SZ", "/d", &icon_str, "/f"])?;
    run_reg(&["add", key, "/v", "UninstallString", "/t", "REG_SZ", "/d", &uninst_str, "/f"])?;
    run_reg(&["add", key, "/v", "NoModify", "/t", "REG_DWORD", "/d", "1", "/f"])?;
    run_reg(&["add", key, "/v", "NoRepair", "/t", "REG_DWORD", "/d", "1", "/f"])?;
    run_reg(&["add", key, "/v", "EstimatedSize", "/t", "REG_DWORD", "/d", "95000", "/f"])?;

    let run_key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    if autostart {
        let val = format!("\"{}\" run", install_dir.join("vaak.exe").display());
        run_reg(&["add", run_key, "/v", "vaak", "/t", "REG_SZ", "/d", &val, "/f"])?;
    } else {
        let _ = run_reg(&["delete", run_key, "/v", "vaak", "/f"]);
    }
    Ok(())
}

#[cfg(windows)]
fn install_wsl_bridge_bytes(bytes: &[u8]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let mut child = Command::new("wsl.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "--",
            "sh",
            "-c",
            "mkdir -p \"$HOME/.local/bin\" && cat > \"$HOME/.local/bin/vaak-bridge\" && chmod +x \"$HOME/.local/bin/vaak-bridge\"",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed launching wsl.exe: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(bytes)
            .map_err(|e| format!("Failed streaming vaak-bridge into WSL2: {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("Failed waiting for WSL2 bridge install: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("WSL2 bridge install failed: {}", err.trim()));
    }
    Ok(())
}

#[tauri::command]
fn get_install_env() -> InstallEnv {
    let dir = default_install_dir();
    let already_installed = dir.join("vaak.exe").exists() || dir.join("vaak-settings.exe").exists();
    InstallEnv {
        mode: if is_uninstall_mode() {
            "uninstall".to_string()
        } else {
            "install".to_string()
        },
        version: app_version(),
        install_dir: dir.to_string_lossy().to_string(),
        already_installed,
        wsl_detected: detect_wsl2(),
        has_bridge_payload: payload_has_bridge(),
    }
}

#[tauri::command]
async fn pick_install_dir(current: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new().set_title("Choose vaak install folder");
        let cur_path = PathBuf::from(&current);
        if cur_path.exists() {
            dialog = dialog.set_directory(&cur_path);
        } else if let Some(parent) = cur_path.parent() {
            if parent.exists() {
                dialog = dialog.set_directory(parent);
            }
        }
        dialog.pick_folder().map(|p| {
            // If the user picks a parent folder like D:\Apps, install cleanly into D:\Apps\vaak.
            if p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case("vaak"))
                .unwrap_or(false)
            {
                p.to_string_lossy().to_string()
            } else {
                p.join("vaak").to_string_lossy().to_string()
            }
        })
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
async fn run_install(
    app: AppHandle,
    install_dir: String,
    autostart: bool,
    install_wsl_bridge: bool,
) -> Result<(), String> {
    let target_dir = PathBuf::from(install_dir.trim());
    if target_dir.as_os_str().is_empty() {
        return Err("Install folder cannot be empty.".to_string());
    }
    if PAYLOAD_ZIP.is_empty() {
        return Err(
            "This setup binary was built without an embedded vaak payload archive.".to_string(),
        );
    }

    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        // Step 0: Stop any running vaak processes so existing binaries can be replaced cleanly.
        emit_progress(&app, 0, 14, "Stopping running vaak processes");
        kill_running_vaak();

        // Step 1: Extract binaries from embedded payload.zip.
        emit_progress(&app, 1, 32, "Extracting daemon, Settings & ONNX runtime");
        fs::create_dir_all(&target_dir)
            .map_err(|e| format!("Could not create {}: {e}", target_dir.display()))?;

        let mut archive = zip::ZipArchive::new(Cursor::new(PAYLOAD_ZIP))
            .map_err(|e| format!("Embedded installer payload is invalid: {e}"))?;

        let total = archive.len().max(1);
        let mut bridge_bytes: Option<Vec<u8>> = None;

        for idx in 0..archive.len() {
            let mut entry = archive
                .by_index(idx)
                .map_err(|e| format!("Failed reading archive entry: {e}"))?;
            let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str == "wsl/vaak-bridge" {
                if install_wsl_bridge {
                    let mut buf = Vec::new();
                    entry
                        .read_to_end(&mut buf)
                        .map_err(|e| format!("Failed reading WSL2 bridge payload: {e}"))?;
                    bridge_bytes = Some(buf);
                }
                continue;
            }
            if entry.is_dir() || rel_str.starts_with("wsl/") {
                continue;
            }
            let out_path = target_dir.join(&rel);
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating {}: {e}", parent.display()))?;
            }
            let mut out_file = fs::File::create(&out_path)
                .map_err(|e| format!("Failed writing {}: {e}", out_path.display()))?;
            io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("Failed extracting {}: {e}", out_path.display()))?;

            let pct = 32 + (((idx + 1) * 40) / total) as u8;
            emit_progress(&app, 1, pct.min(72), "Extracting daemon, Settings & ONNX runtime");
        }

        // Copy installer executable as vaak-uninstall.exe for Add/Remove Programs.
        if let Ok(cur_exe) = env::current_exe() {
            let uninst_path = target_dir.join("vaak-uninstall.exe");
            let same = cur_exe
                .canonicalize()
                .ok()
                .zip(uninst_path.canonicalize().ok())
                .map(|(a, b)| a == b)
                .unwrap_or(false);
            if !same {
                let _ = fs::copy(&cur_exe, &uninst_path);
            }
        }

        // Step 2: Start Menu shortcuts, Add/Remove Programs, and startup entry.
        emit_progress(&app, 2, 82, "Creating Start Menu shortcut & uninstaller");
        #[cfg(windows)]
        {
            create_start_menu_shortcuts(&target_dir)?;
            register_uninstall_and_autostart(&target_dir, autostart)?;
        }
        #[cfg(not(windows))]
        {
            let _ = autostart;
        }

        // Step 3: Optional WSL2 terminal bridge.
        if install_wsl_bridge {
            if let Some(bytes) = bridge_bytes {
                emit_progress(&app, 3, 92, "Installing WSL2 bridge (~/.local/bin/vaak-bridge)");
                #[cfg(windows)]
                {
                    // Non-fatal if WSL2 is mid-update; report clearly only if it fails.
                    install_wsl_bridge_bytes(&bytes)?;
                }
                #[cfg(not(windows))]
                {
                    let _ = bytes;
                }
            }
        }

        emit_progress(&app, 4, 100, "Done");
        Ok(())
    })
    .await
    .map_err(|e| format!("Installer task panicked: {e}"))?
}

#[tauri::command]
async fn run_uninstall(install_dir: String, remove_user_data: bool) -> Result<(), String> {
    let target_dir = PathBuf::from(install_dir.trim());
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        kill_running_vaak();

        #[cfg(windows)]
        {
            let _ = run_reg(&[
                "delete",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "vaak",
                "/f",
            ]);
            let _ = run_reg(&[
                "delete",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\vaak",
                "/f",
            ]);

            if let Ok(appdata) = env::var("APPDATA") {
                let menu_dir = PathBuf::from(&appdata)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs")
                    .join("vaak");
                let _ = fs::remove_dir_all(&menu_dir);

                if remove_user_data {
                    let user_data = PathBuf::from(&appdata).join("vaak");
                    let _ = fs::remove_dir_all(&user_data);
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = remove_user_data;
        }

        // Remove extracted binaries immediately; self-delete of vaak-uninstall.exe runs on exit.
        for file in [
            "vaak.exe",
            "vaak-settings.exe",
            "vaak-stt-onnx.exe",
            "DirectML.dll",
        ] {
            let p = target_dir.join(file);
            if p.exists() {
                let _ = fs::remove_file(&p);
            }
        }

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let dir_str = target_dir.to_string_lossy().replace('"', "");
            if !dir_str.is_empty() && dir_str.to_ascii_lowercase().contains("vaak") {
                let _ = Command::new("cmd.exe")
                    .creation_flags(CREATE_NO_WINDOW)
                    .args([
                        "/C",
                        &format!("ping 127.0.0.1 -n 3 >NUL & rmdir /S /Q \"{}\"", dir_str),
                    ])
                    .spawn();
            }
        }

        Ok(())
    })
    .await
    .map_err(|e| format!("Uninstaller task panicked: {e}"))?
}

#[tauri::command]
fn launch_vaak_settings(install_dir: String) -> Result<(), String> {
    let exe = PathBuf::from(install_dir).join("vaak-settings.exe");
    if !exe.exists() {
        return Err(format!("Could not find {}", exe.display()));
    }
    Command::new(&exe)
        .spawn()
        .map_err(|e| format!("Failed launching vaak-settings.exe: {e}"))?;
    Ok(())
}

#[tauri::command]
fn show_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
    }
}

#[tauri::command]
fn close_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.close();
    }
}

fn main() {
    let uninstall = is_uninstall_mode();
    tauri::Builder::default()
        .setup(move |app| {
            if let Some(win) = app.get_webview_window("main") {
                if uninstall {
                    let _ = win.set_title("Uninstall vaak");
                    let _ = win.set_size(tauri::LogicalSize::new(480.0, 290.0));
                    let _ = win.center();
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_install_env,
            pick_install_dir,
            run_install,
            run_uninstall,
            launch_vaak_settings,
            show_window,
            close_window,
        ])
        .run(tauri::generate_context!())
        .expect("error while running vaak Setup");
}
