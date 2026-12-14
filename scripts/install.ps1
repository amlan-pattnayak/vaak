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
    [string]$InstallDir = "",
    [switch]$NoWsl,
    [switch]$NoLaunch
)

$ErrorActionPreference = "Stop"
$Repo = "amlan-pattnayak/vaak"
$Headers = @{ "User-Agent" = "vaak-installer" }
$UninstReg = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\vaak"

# Reuse registered InstallLocation on upgrades when -InstallDir was not explicitly passed
if (-not $InstallDir) {
    if (Test-Path $UninstReg) {
        $regLoc = (Get-ItemProperty -Path $UninstReg -Name "InstallLocation" -ErrorAction SilentlyContinue).InstallLocation
        if ($regLoc) { $InstallDir = $regLoc }
    }
    if (-not $InstallDir) {
        $InstallDir = Join-Path $env:LOCALAPPDATA "vaak"
    }
}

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
$sumsAsset = $release.assets | Where-Object { $_.name -eq "SHA256SUMS.txt" } | Select-Object -First 1
if (-not $sumsAsset) {
    throw "Release $tag is missing SHA256SUMS.txt; aborting unverified install."
}

function Get-ExpectedHash([string]$SumsText, [string]$FileName) {
    foreach ($line in ($SumsText -split "`r?`n")) {
        $trimmed = $line.Trim()
        if ($trimmed -match '^([0-9a-fA-F]{64})\s+\*?(.+)$') {
            if ($Matches[2].Trim() -eq $FileName) {
                return $Matches[1].ToLowerInvariant()
            }
        }
    }
    return $null
}

# 2. Download and verify SHA-256 before touching any existing installation
$tmpDir = Join-Path $env:TEMP ("vaak-install-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
New-Item -ItemType Directory -Force -Path $tmpDir, $InstallDir | Out-Null

try {
    $sumsPath = Join-Path $tmpDir "SHA256SUMS.txt"
    Write-Host "-> Fetching SHA256SUMS.txt..."
    Invoke-WebRequest -Uri $sumsAsset.browser_download_url -OutFile $sumsPath -Headers $Headers
    $sumsText = Get-Content -Path $sumsPath -Raw

    $expectedZipHash = Get-ExpectedHash $sumsText "vaak-win-x64.zip"
    if (-not $expectedZipHash) {
        throw "SHA256SUMS.txt does not contain a checksum for vaak-win-x64.zip."
    }

    $zipPath = Join-Path $tmpDir "vaak-win-x64.zip"
    Write-Host "-> Downloading vaak-win-x64.zip..."
    Invoke-WebRequest -Uri $winZip.browser_download_url -OutFile $zipPath -Headers $Headers

    $actualZipHash = (Get-FileHash -Algorithm SHA256 -Path $zipPath).Hash.ToLowerInvariant()
    if ($actualZipHash -ne $expectedZipHash) {
        throw "SHA-256 mismatch for vaak-win-x64.zip (expected $expectedZipHash, got $actualZipHash)."
    }
    Write-Host "   [OK] SHA-256 verified" -ForegroundColor Green

    # 3. Stop only vaak-owned processes inside $InstallDir or %APPDATA%\vaak\bin\
    Write-Host "-> Stopping running vaak processes (if any)..."
    $dstNorm = [System.IO.Path]::GetFullPath($InstallDir).TrimEnd('\') + '\'
    $binNorm = [System.IO.Path]::GetFullPath((Join-Path $env:APPDATA "vaak\bin")).TrimEnd('\') + '\'
    foreach ($p in @("vaak", "vaak-settings", "vaak-stt-onnx", "whisper-server", "llama-server")) {
        Get-Process -Name $p -ErrorAction SilentlyContinue | Where-Object {
            $_.Path -and (
                $_.Path.StartsWith($dstNorm, [System.StringComparison]::OrdinalIgnoreCase) -or
                $_.Path.StartsWith($binNorm, [System.StringComparison]::OrdinalIgnoreCase)
            )
        } | Stop-Process -Force -ErrorAction SilentlyContinue
    }
    Start-Sleep -Milliseconds 400

    Write-Host "-> Installing into $InstallDir..."
    Expand-Archive -Path $zipPath -DestinationPath $InstallDir -Force

    # 4. Create Start Menu shortcut and update Uninstall registration
    $smDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\vaak"
    New-Item -ItemType Directory -Force -Path $smDir | Out-Null
    $shell = New-Object -ComObject WScript.Shell
    $lnk = $shell.CreateShortcut((Join-Path $smDir "vaak.lnk"))
    $lnk.TargetPath = Join-Path $InstallDir "vaak-settings.exe"
    $lnk.WorkingDirectory = $InstallDir
    $lnk.IconLocation = (Join-Path $InstallDir "vaak-settings.exe") + ",0"
    $lnk.Save()

    New-Item -Path $UninstReg -Force | Out-Null
    $ver = $tag.TrimStart("v")
    Set-ItemProperty -Path $UninstReg -Name "DisplayName" -Value "vaak"
    Set-ItemProperty -Path $UninstReg -Name "DisplayVersion" -Value $ver
    Set-ItemProperty -Path $UninstReg -Name "Publisher" -Value "vaak"
    Set-ItemProperty -Path $UninstReg -Name "InstallLocation" -Value $InstallDir
    Set-ItemProperty -Path $UninstReg -Name "DisplayIcon" -Value (Join-Path $InstallDir "vaak-settings.exe")

    # 5. Optional WSL2 bridge install (when WSL2 is available and checksum is present)
    if (-not $NoWsl) {
        $bridgeAsset = $release.assets | Where-Object { $_.name -eq "vaak-bridge-linux-x64" } | Select-Object -First 1
        $expectedBridgeHash = Get-ExpectedHash $sumsText "vaak-bridge-linux-x64"
        $wslCmd = Get-Command wsl.exe -ErrorAction SilentlyContinue
        if ($bridgeAsset -and $expectedBridgeHash -and $wslCmd) {
            try {
                $wslCheck = & wsl.exe -e sh -c "echo ok" 2>$null
                if ($LASTEXITCODE -eq 0 -and ($wslCheck -match "ok")) {
                    Write-Host "-> WSL2 detected: installing vaak-bridge into ~/.local/bin/vaak-bridge..."
                    $bridgeWin = Join-Path $tmpDir "vaak-bridge"
                    Invoke-WebRequest -Uri $bridgeAsset.browser_download_url -OutFile $bridgeWin -Headers $Headers
                    $actualBridgeHash = (Get-FileHash -Algorithm SHA256 -Path $bridgeWin).Hash.ToLowerInvariant()
                    if ($actualBridgeHash -ne $expectedBridgeHash) {
                        throw "SHA-256 mismatch for vaak-bridge-linux-x64."
                    }
                    $wslPath = (& wsl.exe wslpath -a ($bridgeWin -replace '\\', '/')).Trim()
                    & wsl.exe -e sh -c "mkdir -p ~/.local/bin && cp '$wslPath' ~/.local/bin/vaak-bridge && chmod +x ~/.local/bin/vaak-bridge"
                    if ($LASTEXITCODE -eq 0) {
                        Write-Host "   [OK] Installed verified WSL2 bridge at ~/.local/bin/vaak-bridge" -ForegroundColor Green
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
Write-Host "Next: open vaak from the Start Menu, pick a speech model in Welcome or Models, and start dictating.`n"

if (-not $NoLaunch) {
    Start-Process (Join-Path $InstallDir "vaak-settings.exe")
}
