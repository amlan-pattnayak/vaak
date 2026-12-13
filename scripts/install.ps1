<#
.SYNOPSIS
  Installs or updates vaak on Windows 11 (and optionally installs vaak-bridge into WSL2).
.DESCRIPTION
  Run from Windows PowerShell:
    irm https://raw.githubusercontent.com/amlan-pattnayak/vaak/main/scripts/install.ps1 | iex
  Optional flags when run as a script:
    .\install.ps1 -Version v0.1.0-alpha.1 -NoWsl -NoLaunch
#>
param(
    [string]$Version = "",
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "vaak"),
    [switch]$NoWsl,
    [switch]$NoLaunch
)

$ErrorActionPreference = "Stop"
$Repo = "amlan-pattnayak/vaak"
$Headers = @{ "User-Agent" = "vaak-installer" }

Write-Host "`nvaak installer (Windows 11 + optional WSL2 bridge)" -ForegroundColor Cyan

# 1. Resolve target GitHub Release (supports alpha/prerelease tags)
if ($Version) {
    $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/tags/$Version" -Headers $Headers
} else {
    $releases = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases?per_page=10" -Headers $Headers
    $release = $releases | Where-Object { -not $_.draft -and $_.assets.Count -gt 0 } | Select-Object -First 1
}

if (-not $release) {
    throw "No published GitHub Release found for $Repo."
}

$tag = $release.tag_name
Write-Host "-> Release: $tag"

$winZip = $release.assets | Where-Object { $_.name -eq "vaak-win-x64.zip" } | Select-Object -First 1
if (-not $winZip) {
    throw "Release $tag is missing vaak-win-x64.zip."
}

# 2. Stop any running vaak processes before replacing binaries
Write-Host "-> Stopping running vaak processes (if any)..."
Get-Process vaak, vaak-settings, vaak-stt-onnx, whisper-server, llama-server -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 350

# 3. Download and extract Windows binaries into %LOCALAPPDATA%\vaak
$tmpDir = Join-Path $env:TEMP ("vaak-install-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
New-Item -ItemType Directory -Force -Path $tmpDir, $InstallDir | Out-Null

try {
    $zipPath = Join-Path $tmpDir "vaak-win-x64.zip"
    Write-Host "-> Downloading vaak-win-x64.zip..."
    Invoke-WebRequest -Uri $winZip.browser_download_url -OutFile $zipPath -Headers $Headers

    Write-Host "-> Installing into $InstallDir..."
    Expand-Archive -Path $zipPath -DestinationPath $InstallDir -Force

    # 4. Create Start Menu shortcut
    $smDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\vaak"
    New-Item -ItemType Directory -Force -Path $smDir | Out-Null
    $shell = New-Object -ComObject WScript.Shell
    $lnk = $shell.CreateShortcut((Join-Path $smDir "vaak.lnk"))
    $lnk.TargetPath = Join-Path $InstallDir "vaak-settings.exe"
    $lnk.WorkingDirectory = $InstallDir
    $lnk.IconLocation = (Join-Path $InstallDir "vaak-settings.exe") + ",0"
    $lnk.Save()

    # 5. Optional WSL2 bridge install (when WSL2 is available)
    if (-not $NoWsl) {
        $bridgeAsset = $release.assets | Where-Object { $_.name -eq "vaak-bridge-linux-x64" } | Select-Object -First 1
        $wslCmd = Get-Command wsl.exe -ErrorAction SilentlyContinue
        if ($bridgeAsset -and $wslCmd) {
            try {
                $wslCheck = & wsl.exe -e sh -c "echo ok" 2>$null
                if ($LASTEXITCODE -eq 0 -and ($wslCheck -match "ok")) {
                    Write-Host "-> WSL2 detected: installing vaak-bridge into ~/.local/bin/vaak-bridge..."
                    $bridgeWin = Join-Path $tmpDir "vaak-bridge"
                    Invoke-WebRequest -Uri $bridgeAsset.browser_download_url -OutFile $bridgeWin -Headers $Headers
                    $wslPath = (& wsl.exe wslpath -a ($bridgeWin -replace '\\', '/')).Trim()
                    & wsl.exe -e sh -c "mkdir -p ~/.local/bin && cp '$wslPath' ~/.local/bin/vaak-bridge && chmod +x ~/.local/bin/vaak-bridge"
                    if ($LASTEXITCODE -eq 0) {
                        Write-Host "   [OK] Installed WSL2 bridge at ~/.local/bin/vaak-bridge" -ForegroundColor Green
                    }
                }
            } catch {
                Write-Host "   [SKIP] WSL2 bridge skipped ($($_.Exception.Message))" -ForegroundColor Yellow
            }
        }
    }
} finally {
    Remove-Item -Path $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "`nInstalled vaak $tag to $InstallDir" -ForegroundColor Green
Write-Host "Next: open vaak from the Start Menu, download a speech model in Models, and click Start vaak.`n"

if (-not $NoLaunch) {
    Start-Process (Join-Path $InstallDir "vaak-settings.exe")
}
