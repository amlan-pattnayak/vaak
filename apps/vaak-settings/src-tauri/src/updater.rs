//! In-app GitHub Releases updater for `vaak-settings`.
//!
//! Queries GitHub Releases (`amlan-pattnayak/vaak`), compares semantic versions (including alpha/beta
//! prereleases), downloads `vaak-win-x64.zip` (+ optional `vaak-bridge-linux-x64`) with SHA-256
//! verification against `SHA256SUMS.txt`, extracts into a staging folder, and hands off a clean
//! hidden PowerShell swap script that restarts `vaak-settings.exe` on the new version.

use std::cmp::Ordering;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

const REPO: &str = "amlan-pattnayak/vaak";

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn current_app_version() -> String {
    option_env!("VAAK_VERSION")
        .filter(|v| !v.is_empty())
        .unwrap_or(env!("CARGO_PKG_VERSION"))
        .trim_start_matches('v')
        .to_string()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub name: String,
    pub published_at: String,
    pub prerelease: bool,
    pub body: String,
    pub html_url: String,
    pub zip_url: Option<String>,
    pub zip_size_mb: u64,
    pub bridge_url: Option<String>,
    pub checksums_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub update_available: bool,
    pub latest: Option<ReleaseInfo>,
    pub releases: Vec<ReleaseInfo>,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
    pub tag: String,
    pub state: String, // "downloading" | "verifying" | "ready" | "error"
    pub pct: u8,
    pub done_mb: u64,
    pub total_mb: u64,
    pub stage: String,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedVersion {
    major: u64,
    minor: u64,
    patch: u64,
    /// None = stable release (sorts HIGHER than any prerelease of the same major.minor.patch).
    pre: Option<Vec<PreIdent>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreIdent {
    Num(u64),
    Str(String),
}

impl Ord for PreIdent {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (PreIdent::Num(a), PreIdent::Num(b)) => a.cmp(b),
            (PreIdent::Num(_), PreIdent::Str(_)) => Ordering::Less,
            (PreIdent::Str(_), PreIdent::Num(_)) => Ordering::Greater,
            (PreIdent::Str(a), PreIdent::Str(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreIdent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ParsedVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}

impl PartialOrd for ParsedVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn parse_version(raw: &str) -> Option<ParsedVersion> {
    let trimmed = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let without_build = trimmed.split('+').next().unwrap_or(trimmed);
    let (core, pre_str) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (without_build, None),
    };
    let mut nums = core.split('.');
    let major = nums.next()?.parse::<u64>().ok()?;
    let minor = nums.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = nums.next().unwrap_or("0").parse::<u64>().ok()?;
    let pre = pre_str.map(|p| {
        p.split('.')
            .map(|tok| match tok.parse::<u64>() {
                Ok(n) => PreIdent::Num(n),
                Err(_) => PreIdent::Str(tok.to_ascii_lowercase()),
            })
            .collect()
    });
    Some(ParsedVersion {
        major,
        minor,
        patch,
        pre,
    })
}

pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(cand), Some(cur)) => cand > cur,
        _ => false,
    }
}

/// The release to offer as an update: the highest version among the installable releases
/// that are newer than `current`. Installable means it has both an archive for this platform
/// and `SHA256SUMS.txt`: `download_update` refuses to install without the checksums, so
/// offering a release that lacks them would offer a download that can only fail.
///
/// Every release is considered, not only the first. GitHub lists releases by publish date, so
/// the first may be one this build should not move to (a beta, for a CI build of the same
/// version) while a later entry is one it should (that version's stable release).
fn pick_update<'a>(releases: &'a [ReleaseInfo], current: &str) -> Option<&'a ReleaseInfo> {
    releases
        .iter()
        .filter(|r| {
            r.zip_url.is_some()
                && r.checksums_url.is_some()
                && is_newer_version(&r.version, current)
        })
        .max_by(|a, b| parse_version(&a.version).cmp(&parse_version(&b.version)))
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!("vaak-settings/{}", current_app_version()))
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

fn download_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!("vaak-settings/{}", current_app_version()))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

fn sanitize_tag(tag: &str) -> Result<String, String> {
    let clean: String = tag
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
        .collect();
    if clean.is_empty() || clean.contains("..") {
        return Err("Invalid release tag.".to_string());
    }
    Ok(clean)
}

fn update_stage_root(tag: &str) -> Result<PathBuf, String> {
    let clean = sanitize_tag(tag)?;
    Ok(env::temp_dir().join("vaak-update").join(clean))
}

fn parse_checksum_for(text: &str, filename: &str) -> Option<String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?;
        if name.trim_start_matches('*').eq_ignore_ascii_case(filename)
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[cfg(windows)]
fn detect_wsl2() -> bool {
    use std::os::windows::process::CommandExt;
    let out = Command::new("wsl.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["--list", "--quiet"])
        .output();
    match out {
        Ok(o) if o.status.success() => {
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
#[allow(dead_code)]
fn detect_wsl2() -> bool {
    false
}

#[tauri::command]
pub async fn check_updates(include_prerelease: bool) -> Result<UpdateCheckResult, String> {
    let client = http_client()?;
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=15");
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub Releases: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub Releases returned HTTP {}", resp.status()));
    }

    let raw: Vec<GhRelease> = resp
        .json()
        .await
        .map_err(|e| format!("Could not parse GitHub Releases response: {e}"))?;

    let current = current_app_version();
    let releases: Vec<ReleaseInfo> = raw
        .into_iter()
        .filter(|r| !r.draft && (include_prerelease || !r.prerelease))
        .map(|r| {
            #[cfg(windows)]
            const RELEASE_ARCHIVE: &str = "vaak-win-x64.zip";
            #[cfg(not(windows))]
            const RELEASE_ARCHIVE: &str = "vaak-linux-x64.tar.gz";

            let zip_asset = r
                .assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case(RELEASE_ARCHIVE));
            let bridge_asset = r
                .assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case("vaak-bridge-linux-x64"));
            let sums_asset = r
                .assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"));

            let ver = r.tag_name.trim_start_matches('v').to_string();
            ReleaseInfo {
                tag: r.tag_name.clone(),
                version: ver,
                name: r
                    .name
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| r.tag_name.clone()),
                published_at: r.published_at.unwrap_or_default(),
                prerelease: r.prerelease,
                body: r.body.unwrap_or_default(),
                html_url: r.html_url,
                zip_url: zip_asset.map(|a| a.browser_download_url.clone()),
                zip_size_mb: zip_asset
                    .map(|a| (a.size + 500_000) / 1_000_000)
                    .unwrap_or(0),
                bridge_url: bridge_asset.map(|a| a.browser_download_url.clone()),
                checksums_url: sums_asset.map(|a| a.browser_download_url.clone()),
            }
        })
        .collect();

    // The release to offer is the newest one this build can move to, wherever it sits in
    // GitHub's list (which is by publish date, not by version). With none to offer,
    // `latest` is the most recently published release, shown as "up to date".
    let update = pick_update(&releases, &current).cloned();
    let update_available = update.is_some();
    let latest = update.or_else(|| releases.first().cloned());

    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    Ok(UpdateCheckResult {
        current_version: current,
        update_available,
        latest,
        releases,
        checked_at: format!("{now_secs}"),
    })
}

fn emit_upd(
    app: &AppHandle,
    tag: &str,
    state: &str,
    pct: u8,
    done_mb: u64,
    total_mb: u64,
    stage: &str,
    error: Option<String>,
) {
    let _ = app.emit(
        "vaak:update-progress",
        UpdateProgressEvent {
            tag: tag.to_string(),
            state: state.to_string(),
            pct,
            done_mb,
            total_mb,
            stage: stage.to_string(),
            error,
        },
    );
}

#[tauri::command]
pub async fn download_update(
    app: AppHandle,
    tag: String,
    zip_url: String,
    checksums_url: Option<String>,
    bridge_url: Option<String>,
) -> Result<(), String> {
    if !zip_url.starts_with("https://") {
        return Err("Update URL must use HTTPS.".to_string());
    }
    let stage_root = update_stage_root(&tag)?;
    let _ = tokio::fs::remove_dir_all(&stage_root).await;
    tokio::fs::create_dir_all(&stage_root)
        .await
        .map_err(|e| format!("Failed creating staging folder: {e}"))?;

    let client = download_client()?;

    // Fetch SHA256SUMS.txt first — required so we never declare an unverified archive "SHA-256 verified".
    emit_upd(&app, &tag, "downloading", 0, 0, 0, "Fetching release checksums…", None);
    let checksums_url = match checksums_url {
        Some(u) if u.starts_with("https://") => u,
        _ => {
            let _ = tokio::fs::remove_dir_all(&stage_root).await;
            let msg = "Release is missing SHA256SUMS.txt. Aborting update for safety.".to_string();
            emit_upd(&app, &tag, "error", 0, 0, 0, "Verification failed", Some(msg.clone()));
            return Err(msg);
        }
    };
    let checksums_resp = client.get(&checksums_url).send().await.map_err(|e| {
        let msg = format!("Could not fetch SHA256SUMS.txt: {e}");
        emit_upd(&app, &tag, "error", 0, 0, 0, "Verification failed", Some(msg.clone()));
        msg
    })?;
    if !checksums_resp.status().is_success() {
        let _ = tokio::fs::remove_dir_all(&stage_root).await;
        let msg = format!(
            "Failed fetching SHA256SUMS.txt (HTTP {}). Aborting update for safety.",
            checksums_resp.status()
        );
        emit_upd(&app, &tag, "error", 0, 0, 0, "Verification failed", Some(msg.clone()));
        return Err(msg);
    }
    let checksums_txt = checksums_resp.text().await.map_err(|e| {
        let msg = format!("Could not read SHA256SUMS.txt: {e}");
        emit_upd(&app, &tag, "error", 0, 0, 0, "Verification failed", Some(msg.clone()));
        msg
    })?;
    #[cfg(windows)]
    const RELEASE_ARCHIVE: &str = "vaak-win-x64.zip";
    #[cfg(not(windows))]
    const RELEASE_ARCHIVE: &str = "vaak-linux-x64.tar.gz";

    let expected_zip_hash = match parse_checksum_for(&checksums_txt, RELEASE_ARCHIVE) {
        Some(h) => h,
        None => {
            let _ = tokio::fs::remove_dir_all(&stage_root).await;
            let msg = format!(
                "SHA256SUMS.txt does not contain a valid entry for {RELEASE_ARCHIVE}. Aborting."
            );
            emit_upd(&app, &tag, "error", 0, 0, 0, "Verification failed", Some(msg.clone()));
            return Err(msg);
        }
    };

    emit_upd(&app, &tag, "downloading", 0, 0, 0, "Connecting to GitHub…", None);

    let mut resp = client
        .get(&zip_url)
        .send()
        .await
        .map_err(|e| {
            let msg = format!("Network error downloading update: {e}");
            emit_upd(&app, &tag, "error", 0, 0, 0, "Download failed", Some(msg.clone()));
            msg
        })?;

    if !resp.status().is_success() {
        let msg = format!("Download failed (HTTP {})", resp.status());
        emit_upd(&app, &tag, "error", 0, 0, 0, "Download failed", Some(msg.clone()));
        return Err(msg);
    }

    let total_bytes = resp.content_length().unwrap_or(38_000_000);
    let total_mb = (total_bytes + 500_000) / 1_000_000;
    let zip_path = stage_root.join(RELEASE_ARCHIVE);
    let mut file = tokio::fs::File::create(&zip_path)
        .await
        .map_err(|e| format!("Failed creating update archive: {e}"))?;

    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_pct: u8 = 0;

    while let Some(chunk) = resp.chunk().await.map_err(|e| {
        let msg = format!("Download interrupted: {e}");
        emit_upd(&app, &tag, "error", last_pct, downloaded / 1_000_000, total_mb, "Download failed", Some(msg.clone()));
        msg
    })? {
        use tokio::io::AsyncWriteExt;
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Disk write error: {e}"))?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;
        let pct = ((downloaded * 100) / total_bytes.max(1)).min(99) as u8;
        if pct != last_pct {
            last_pct = pct;
            emit_upd(
                &app,
                &tag,
                "downloading",
                pct,
                downloaded / 1_000_000,
                total_mb,
                &format!("Downloading {tag}…"),
                None,
            );
        }
    }
    file.sync_all().await.ok();
    drop(file);

    // Verify SHA-256 checksum against the published SHA256SUMS.txt entry.
    emit_upd(&app, &tag, "verifying", 99, total_mb, total_mb, "Verifying SHA-256 checksum…", None);
    let actual_hex = to_hex(&hasher.finalize());
    if actual_hex != expected_zip_hash {
        let _ = tokio::fs::remove_dir_all(&stage_root).await;
        let msg = "SHA-256 checksum mismatch. Aborting update for safety.".to_string();
        emit_upd(&app, &tag, "error", 0, 0, total_mb, "Verification failed", Some(msg.clone()));
        return Err(msg);
    }

    // Extract update archive into staged/ directory.
    let staged_dir = stage_root.join("staged");
    let zip_clone = zip_path.clone();
    let staged_clone = staged_dir.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        fs::create_dir_all(&staged_clone)
            .map_err(|e| format!("Failed creating staged dir: {e}"))?;
        #[cfg(windows)]
        {
            let f = fs::File::open(&zip_clone).map_err(|e| format!("Failed opening archive: {e}"))?;
            let mut archive =
                zip::ZipArchive::new(f).map_err(|e| format!("Downloaded archive is invalid: {e}"))?;
            for idx in 0..archive.len() {
                let mut entry = archive
                    .by_index(idx)
                    .map_err(|e| format!("Archive read error: {e}"))?;
                let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                    continue;
                };
                if entry.is_dir() {
                    continue;
                }
                let out_path = staged_clone.join(&rel);
                if let Some(parent) = out_path.parent() {
                    fs::create_dir_all(parent).map_err(|e| format!("Failed creating dir: {e}"))?;
                }
                let mut out_f =
                    fs::File::create(&out_path).map_err(|e| format!("Failed writing file: {e}"))?;
                io::copy(&mut entry, &mut out_f).map_err(|e| format!("Extraction failed: {e}"))?;
            }
        }
        #[cfg(target_os = "linux")]
        {
            use flate2::read::GzDecoder;
            use std::os::unix::fs::PermissionsExt;
            let f = fs::File::open(&zip_clone).map_err(|e| format!("Failed opening archive: {e}"))?;
            let mut archive = tar::Archive::new(GzDecoder::new(f));
            for entry in archive.entries().map_err(|e| format!("Downloaded archive is invalid: {e}"))? {
                let mut entry = entry.map_err(|e| format!("Archive read error: {e}"))?;
                let rel = entry.path().map_err(|e| format!("Invalid path: {e}"))?.into_owned();
                if rel.is_absolute()
                    || rel
                        .components()
                        .any(|c| matches!(c, std::path::Component::ParentDir))
                {
                    continue;
                }
                let out_path = staged_clone.join(&rel);
                if entry.header().entry_type().is_dir() {
                    fs::create_dir_all(&out_path).map_err(|e| format!("Failed creating dir: {e}"))?;
                    continue;
                }
                if let Some(parent) = out_path.parent() {
                    fs::create_dir_all(parent).map_err(|e| format!("Failed creating dir: {e}"))?;
                }
                entry.unpack(&out_path).map_err(|e| format!("Extraction failed: {e}"))?;
                if let Ok(mode) = entry.header().mode() {
                    let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(mode));
                }
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Extraction task failed: {e}"))??;

    // Optionally download updated Linux WSL2 bridge binary on Windows if WSL2 is detected.
    #[cfg(windows)]
    if detect_wsl2() {
        if let (Some(ref b_url), Some(expected)) = (
            bridge_url,
            parse_checksum_for(&checksums_txt, "vaak-bridge-linux-x64"),
        ) {
            if b_url.starts_with("https://") {
                if let Ok(r) = client.get(b_url).send().await {
                    if r.status().is_success() {
                        if let Ok(bytes) = r.bytes().await {
                            let mut h = Sha256::new();
                            h.update(&bytes);
                            if to_hex(&h.finalize()) == expected {
                                let _ =
                                    tokio::fs::write(stage_root.join("vaak-bridge"), &bytes).await;
                            }
                        }
                    }
                }
            }
        }
    }

    #[cfg(not(windows))]
    let _ = bridge_url;

    emit_upd(&app, &tag, "ready", 100, total_mb, total_mb, "Ready to install", None);
    Ok(())
}

#[cfg(windows)]
fn install_wsl_bridge_file(path: &Path) {
    use std::os::windows::process::CommandExt;
    let Ok(bytes) = fs::read(path) else { return };
    let Ok(mut child) = Command::new("wsl.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "--",
            "sh",
            "-c",
            "mkdir -p \"$HOME/.local/bin\" && cat > \"$HOME/.local/bin/vaak-bridge\" && chmod +x \"$HOME/.local/bin/vaak-bridge\"",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&bytes);
    }
    let _ = child.wait();
}

#[tauri::command]
pub async fn apply_staged_update(app: AppHandle, tag: String) -> Result<(), String> {
    let stage_root = update_stage_root(&tag)?;
    let staged_dir = stage_root.join("staged");
    #[cfg(windows)]
    let expected_settings = staged_dir.join("vaak-settings.exe");
    #[cfg(not(windows))]
    let expected_settings = staged_dir.join("vaak-settings");
    if !expected_settings.exists() {
        return Err("No verified staged update found. Please download the update again.".to_string());
    }

    let cur_exe = env::current_exe().map_err(|e| format!("Could not resolve current exe: {e}"))?;
    let install_dir = cur_exe
        .parent()
        .ok_or_else(|| "Could not resolve install directory.".to_string())?
        .to_path_buf();

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Update WSL2 bridge now if staged.
        let bridge_file = stage_root.join("vaak-bridge");
        if bridge_file.exists() {
            install_wsl_bridge_file(&bridge_file);
        }

        let sidecar_bin_dir = env::var("APPDATA")
            .map(|a| PathBuf::from(a).join("vaak").join("bin"))
            .unwrap_or_else(|_| install_dir.join("bin"));
        let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
        let ps_script = format!(
            "Start-Sleep -Milliseconds 650\n\
             $src = '{src}'\n\
             $dst = '{dst}'\n\
             $binDir = '{bin_dir}'\n\
             $root = '{root}'\n\
             $dstNorm = [System.IO.Path]::GetFullPath($dst).TrimEnd('\\') + '\\'\n\
             $binNorm = [System.IO.Path]::GetFullPath($binDir).TrimEnd('\\') + '\\'\n\
             $vaakExe = Join-Path $dst 'vaak.exe'\n\
             $settingsExe = Join-Path $dst 'vaak-settings.exe'\n\
             $daemonProcs = @(Get-Process -Name 'vaak' -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -and [string]::Equals($_.Path, $vaakExe, [System.StringComparison]::OrdinalIgnoreCase) }})\n\
             $daemonWasRunning = ($daemonProcs.Count -gt 0)\n\
             foreach ($p in @('vaak', 'vaak-settings', 'vaak-stt-onnx', 'whisper-server', 'llama-server')) {{\n\
               Get-Process -Name $p -ErrorAction SilentlyContinue | Where-Object {{\n\
                 $_.Path -and (\n\
                   $_.Path.StartsWith($dstNorm, [System.StringComparison]::OrdinalIgnoreCase) -or\n\
                   $_.Path.StartsWith($binNorm, [System.StringComparison]::OrdinalIgnoreCase)\n\
                 )\n\
               }} | Stop-Process -Force -ErrorAction SilentlyContinue\n\
             }}\n\
             Start-Sleep -Milliseconds 450\n\
             $backup = Join-Path $root 'backup'\n\
             New-Item -ItemType Directory -Path $backup -Force | Out-Null\n\
             $copied = New-Object System.Collections.Generic.List[string]\n\
             $swapFailed = $false\n\
             foreach ($item in Get-ChildItem -Path $src -File) {{\n\
               $target = Join-Path $dst $item.Name\n\
               if (Test-Path $target) {{\n\
                 try {{\n\
                   Copy-Item -Path $target -Destination (Join-Path $backup $item.Name) -Force -ErrorAction Stop\n\
                 }} catch {{\n\
                   $swapFailed = $true\n\
                   break\n\
                 }}\n\
               }}\n\
               $ok = $false\n\
               for ($i = 0; $i -lt 8; $i++) {{\n\
                 try {{\n\
                   Copy-Item -Path $item.FullName -Destination $target -Force -ErrorAction Stop\n\
                   $ok = $true\n\
                   break\n\
                 }} catch {{\n\
                   Start-Sleep -Milliseconds 300\n\
                 }}\n\
               }}\n\
               if (-not $ok) {{\n\
                 $swapFailed = $true\n\
                 break\n\
               }}\n\
               $copied.Add($item.Name)\n\
             }}\n\
             if ($swapFailed) {{\n\
               foreach ($name in $copied) {{\n\
                 $target = Join-Path $dst $name\n\
                 $bak = Join-Path $backup $name\n\
                 for ($i = 0; $i -lt 4; $i++) {{\n\
                   try {{\n\
                     if (Test-Path $bak) {{\n\
                       Copy-Item -Path $bak -Destination $target -Force -ErrorAction Stop\n\
                     }} else {{\n\
                       Remove-Item -Path $target -Force -ErrorAction Stop\n\
                     }}\n\
                     break\n\
                   }} catch {{\n\
                     Start-Sleep -Milliseconds 250\n\
                   }}\n\
                 }}\n\
               }}\n\
               if ($daemonWasRunning -and (Test-Path $vaakExe)) {{ Start-Process -FilePath $vaakExe -ArgumentList 'run' -WorkingDirectory $dst }}\n\
               if (Test-Path $settingsExe) {{ Start-Process -FilePath $settingsExe -WorkingDirectory $dst }}\n\
               exit 1\n\
             }}\n\
             $ver = '{ver}'\n\
             $reg = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\vaak'\n\
             if (Test-Path $reg) {{ Set-ItemProperty -Path $reg -Name 'DisplayVersion' -Value $ver -ErrorAction SilentlyContinue }}\n\
             if ($daemonWasRunning -and (Test-Path $vaakExe)) {{ Start-Process -FilePath $vaakExe -ArgumentList 'run' -WorkingDirectory $dst }}\n\
             Start-Process -FilePath $settingsExe -WorkingDirectory $dst\n\
             Start-Sleep -Seconds 2\n\
             Remove-Item -Path $root -Recurse -Force -ErrorAction SilentlyContinue\n",
            src = esc(&staged_dir),
            dst = esc(&install_dir),
            bin_dir = esc(&sidecar_bin_dir),
            ver = tag.trim_start_matches('v').replace('\'', ""),
            root = esc(&stage_root),
        );

        let script_path = stage_root.join("apply.ps1");
        fs::write(&script_path, ps_script)
            .map_err(|e| format!("Failed writing updater helper script: {e}"))?;

        Command::new("powershell.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                &script_path.to_string_lossy(),
            ])
            .spawn()
            .map_err(|e| format!("Failed launching updater script: {e}"))?;

        app.exit(0);
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;

        let sh_esc = |p: &Path| p.to_string_lossy().replace('\'', "'\\''");
        let sh_script = format!(
            "#!/bin/sh\n\
             set -eu\n\
             sleep 0.65\n\
             SRC='{src}'\n\
             DST='{dst}'\n\
             ROOT='{root}'\n\
             BACKUP=\"$ROOT/backup\"\n\
             DAEMON_WAS_RUNNING=0\n\
             if pgrep -f \"$DST/vaak run\" >/dev/null 2>&1; then DAEMON_WAS_RUNNING=1; fi\n\
             pkill -f \"$DST/vaak run\" >/dev/null 2>&1 || true\n\
             pkill -f \"$DST/vaak-settings\" >/dev/null 2>&1 || true\n\
             pkill -f \"$DST/vaak-stt-onnx\" >/dev/null 2>&1 || true\n\
             sleep 0.45\n\
             mkdir -p \"$BACKUP\"\n\
             SWAP_FAILED=0\n\
             for f in \"$SRC\"/*; do\n\
               [ -e \"$f\" ] || continue\n\
               name=$(basename \"$f\")\n\
               if [ -e \"$DST/$name\" ]; then cp -a \"$DST/$name\" \"$BACKUP/$name\" || SWAP_FAILED=1; fi\n\
               cp -a \"$f\" \"$DST/$name\" || SWAP_FAILED=1\n\
             done\n\
             if [ \"$SWAP_FAILED\" -ne 0 ]; then\n\
               for b in \"$BACKUP\"/*; do\n\
                 [ -e \"$b\" ] || continue\n\
                 cp -a \"$b\" \"$DST/$(basename \"$b\")\" || true\n\
               done\n\
               [ \"$DAEMON_WAS_RUNNING\" -eq 1 ] && [ -x \"$DST/vaak\" ] && nohup \"$DST/vaak\" run >/dev/null 2>&1 &\n\
               [ -x \"$DST/vaak-settings\" ] && nohup \"$DST/vaak-settings\" >/dev/null 2>&1 &\n\
               exit 1\n\
             fi\n\
             chmod +x \"$DST/vaak\" \"$DST/vaak-settings\" \"$DST/vaak-stt-onnx\" 2>/dev/null || true\n\
             [ \"$DAEMON_WAS_RUNNING\" -eq 1 ] && [ -x \"$DST/vaak\" ] && nohup \"$DST/vaak\" run >/dev/null 2>&1 &\n\
             nohup \"$DST/vaak-settings\" >/dev/null 2>&1 &\n\
             sleep 2\n\
             rm -rf \"$ROOT\"\n",
            src = sh_esc(&staged_dir),
            dst = sh_esc(&install_dir),
            root = sh_esc(&stage_root),
        );
        let script_path = stage_root.join("apply.sh");
        fs::write(&script_path, sh_script)
            .map_err(|e| format!("Failed writing updater helper script: {e}"))?;
        let _ = fs::set_permissions(&script_path, fs::Permissions::from_mode(0o700));
        Command::new("/bin/sh")
            .arg(&script_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed launching updater script: {e}"))?;
        app.exit(0);
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (app, install_dir);
        Err("In-app self-update is not supported on this OS.".to_string())
    }
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") {
        return Err("Only HTTPS URLs can be opened.".to_string());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        Command::new("cmd.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["/C", "start", "", trimmed])
            .spawn()
            .map_err(|e| format!("Failed opening browser: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("Failed opening browser: {e}"))?;
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_alpha_beta_and_stable() {
        assert!(is_newer_version("0.1.0-alpha.2", "0.1.0-alpha.1"));
        assert!(is_newer_version("v0.1.0-alpha.10", "v0.1.0-alpha.2"));
        assert!(is_newer_version("0.1.0-beta.1", "0.1.0-alpha.9"));
        assert!(is_newer_version("0.1.0", "0.1.0-alpha.1"));
        assert!(is_newer_version("0.2.0", "0.1.9"));
        assert!(!is_newer_version("0.1.0-alpha.1", "0.1.0-alpha.1"));
        assert!(!is_newer_version("0.1.0-alpha.1", "0.1.0"));
    }

    #[test]
    fn a_ci_build_is_offered_the_stable_release_but_not_its_prereleases() {
        // CI builds are versioned `<Cargo version>-dev.<run>` (see build.yml).
        assert!(!is_newer_version("0.2.0-alpha.1", "0.2.0-dev.412"));
        assert!(!is_newer_version("0.2.0-alpha.9", "0.2.0-dev.412"));
        assert!(!is_newer_version("0.2.0-beta.1", "0.2.0-dev.412"));
        assert!(is_newer_version("0.2.0", "0.2.0-dev.412"));
        assert!(is_newer_version("0.3.0-alpha.1", "0.2.0-dev.412"));
        // The old hard-coded CI version, for contrast: this is what offered the "update".
        assert!(is_newer_version("0.2.0-alpha.1", "0.1.0-alpha.1"));
    }

    fn release(version: &str, installable: bool) -> ReleaseInfo {
        ReleaseInfo {
            tag: format!("v{version}"),
            version: version.to_string(),
            name: version.to_string(),
            published_at: String::new(),
            prerelease: version.contains('-'),
            body: String::new(),
            html_url: String::new(),
            zip_url: installable.then(|| "https://example.invalid/vaak.zip".to_string()),
            zip_size_mb: 0,
            bridge_url: None,
            checksums_url: installable.then(|| "https://example.invalid/SHA256SUMS.txt".to_string()),
        }
    }

    #[test]
    fn the_update_offered_is_the_newest_eligible_release_not_the_first_listed() {
        let offered = |list: &[ReleaseInfo], current: &str| {
            pick_update(list, current).map(|r| r.version.clone())
        };

        // A beta published after the stable release is listed first. A CI build of that
        // version must not be offered the beta, and must still be offered the stable one.
        let list = [release("0.2.0-beta.1", true), release("0.2.0", true)];
        assert_eq!(offered(&list, "0.2.0-dev.136").as_deref(), Some("0.2.0"));
        // An older build is offered the higher version, not the first listed.
        assert_eq!(offered(&list, "0.1.0").as_deref(), Some("0.2.0"));
        // Nothing newer than the stable release itself.
        assert_eq!(offered(&list, "0.2.0"), None);

        // A patch to an old line published after a newer release.
        let list = [release("0.1.1", true), release("0.2.0-alpha.2", true)];
        assert_eq!(offered(&list, "0.1.0").as_deref(), Some("0.2.0-alpha.2"));
        assert_eq!(offered(&list, "0.2.0-dev.136"), None);

        // A release with no archive for this platform cannot be installed, so the next
        // best is offered.
        let list = [release("0.3.0", false), release("0.2.1", true)];
        assert_eq!(offered(&list, "0.2.0").as_deref(), Some("0.2.1"));
        assert_eq!(offered(&[release("0.3.0", false)], "0.2.0"), None);

        // An archive without `SHA256SUMS.txt` cannot be installed either: the download
        // step refuses it. A complete lower release is offered instead.
        let mut no_sums = release("0.3.0", true);
        no_sums.checksums_url = None;
        assert_eq!(offered(&[no_sums.clone(), release("0.2.1", true)], "0.2.0").as_deref(), Some("0.2.1"));
        assert_eq!(offered(&[no_sums], "0.2.0"), None);
        assert_eq!(offered(&[], "0.2.0"), None);
    }

    #[test]
    fn parses_sha256sums_line() {
        let txt = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  vaak-win-x64.zip\n";
        assert_eq!(
            parse_checksum_for(txt, "vaak-win-x64.zip").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
    }
}
