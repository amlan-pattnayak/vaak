<#
.SYNOPSIS
  Queries GitHub's live releases list (skipping source-only tags like v1.9.6) for
  ggml-org/whisper.cpp and ggml-org/llama.cpp, checks your NVIDIA driver's max CUDA
  version via nvidia-smi, and downloads compatible Windows x64 GPU binaries into
  isolated subfolders under %APPDATA%\vaak\bin\.
.DESCRIPTION
  Run from Windows PowerShell:
    powershell -ExecutionPolicy Bypass -File .\scripts\fetch-sidecars.ps1
#>

$ErrorActionPreference = "Stop"

$BinRoot = Join-Path $env:APPDATA "vaak\bin"
$WhisperDir = Join-Path $BinRoot "whisper"
$LlamaDir = Join-Path $BinRoot "llama"
$TempDir = Join-Path $env:TEMP "vaak-sidecar-dl"

New-Item -ItemType Directory -Force -Path $WhisperDir, $LlamaDir, $TempDir | Out-Null

# 1. Detect live NVIDIA driver max CUDA version
$MaxCuda = $null
try {
    $smi = & nvidia-smi 2>$null | Out-String
    if ($smi -match "CUDA Version:\s*([0-9]+\.[0-9]+)") {
        $MaxCuda = [version]$Matches[1]
        Write-Host "[GPU] Detected NVIDIA driver max CUDA version: $MaxCuda"
    }
} catch {
    Write-Host "[GPU] nvidia-smi not found."
}

function Download-And-Extract {
    param([string]$Url, [string]$ZipName, [string]$DestDir)
    $ZipPath = Join-Path $TempDir $ZipName
    Write-Host "   [GET]     $ZipName"
    Invoke-WebRequest -Uri $Url -OutFile $ZipPath
    Write-Host "   [EXTRACT] -> $DestDir"
    Expand-Archive -Path $ZipPath -DestinationPath $DestDir -Force
    Remove-Item $ZipPath -Force
}

function Pick-Best-CudaAsset {
    param($Assets, [string]$Pattern, [version]$MaxVer)
    $candidates = @()
    foreach ($a in $Assets) {
        if ($a.name -match $Pattern) {
            $raw = $Matches[1]
            $parts = $raw.Split(".")
            $norm = [version]("$($parts[0]).$($parts[1])")
            if (-not $MaxVer -or $norm -le $MaxVer) {
                $candidates += [PSCustomObject]@{ Asset = $a; Ver = $norm; RawVer = $raw }
            }
        }
    }
    return $candidates | Sort-Object Ver -Descending | Select-Object -First 1
}

# 2. Fetch whisper.cpp (scan recent releases to skip source-only tags like v1.9.6)
Write-Host "`n1) Scanning recent ggml-org/whisper.cpp releases for compatible Windows GPU build..."
$whisperRels = Invoke-RestMethod -Uri "https://api.github.com/repos/ggml-org/whisper.cpp/releases?per_page=10" -Headers @{ "User-Agent" = "vaak-setup" }
$whisperPick = $null
$whisperTag = $null

foreach ($rel in $whisperRels) {
    if (-not $rel.assets -or $rel.assets.Count -eq 0) { continue }
    $cuda = Pick-Best-CudaAsset -Assets $rel.assets -Pattern "whisper-bin-win-cuda-([0-9]+\.[0-9]+(?:\.[0-9]+)?)-x64\.zip$" -MaxVer $MaxCuda
    if ($cuda) {
        $whisperPick = $cuda.Asset
        $whisperTag = $rel.tag_name
        break
    }
    $fallback = $rel.assets | Where-Object { $_.name -eq "whisper-bin-x64.zip" } | Select-Object -First 1
    if ($fallback) {
        $whisperPick = $fallback
        $whisperTag = $rel.tag_name
        break
    }
}
if (-not $whisperPick) {
    throw "Could not find any Windows x64 zip in the last 10 whisper.cpp releases."
}
Write-Host "   Selected release: $whisperTag -> $($whisperPick.name)"
Download-And-Extract -Url $whisperPick.browser_download_url -ZipName $whisperPick.name -DestDir $WhisperDir

# 3. Fetch llama.cpp (scan recent releases to skip in-progress builds)
Write-Host "`n2) Scanning recent ggml-org/llama.cpp releases for compatible Windows GPU build..."
$llamaRels = Invoke-RestMethod -Uri "https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=10" -Headers @{ "User-Agent" = "vaak-setup" }
$llamaPick = $null
$cudartPick = $null
$llamaTag = $null

foreach ($rel in $llamaRels) {
    if (-not $rel.assets -or $rel.assets.Count -eq 0) { continue }
    $cuda = Pick-Best-CudaAsset -Assets $rel.assets -Pattern "^llama-.*-bin-win-cuda-([0-9]+\.[0-9]+)-x64\.zip$" -MaxVer $MaxCuda
    if ($cuda) {
        $llamaPick = $cuda.Asset
        $cudartPick = $rel.assets | Where-Object { $_.name -eq "cudart-llama-bin-win-cuda-$($cuda.RawVer)-x64.zip" } | Select-Object -First 1
        $llamaTag = $rel.tag_name
        break
    }
    $vulkan = $rel.assets | Where-Object { $_.name -match "^llama-.*-bin-win-vulkan-x64\.zip$" } | Select-Object -First 1
    if ($vulkan) {
        $llamaPick = $vulkan
        $llamaTag = $rel.tag_name
        break
    }
}
if (-not $llamaPick) {
    throw "Could not find any compatible Windows CUDA/Vulkan x64 zip in the last 10 llama.cpp releases."
}
Write-Host "   Selected release: $llamaTag -> $($llamaPick.name)"
Download-And-Extract -Url $llamaPick.browser_download_url -ZipName $llamaPick.name -DestDir $LlamaDir
if ($cudartPick) {
    Write-Host "   Matching CUDA runtime: $($cudartPick.name)"
    Download-And-Extract -Url $cudartPick.browser_download_url -ZipName $cudartPick.name -DestDir $LlamaDir
}

# 4. Verify extracted executables
Write-Host "`n3) Verifying extracted binaries..."
$wExe = Get-ChildItem -Path $WhisperDir -Recurse -Filter "whisper-server.exe" | Select-Object -First 1
$lExe = Get-ChildItem -Path $LlamaDir -Recurse -Filter "llama-server.exe" | Select-Object -First 1

if ($wExe) { Write-Host "   [OK] whisper-server.exe -> $($wExe.FullName)" } else { Write-Host "   [WARN] whisper-server.exe not found in $WhisperDir" }
if ($lExe) { Write-Host "   [OK] llama-server.exe   -> $($lExe.FullName)" } else { Write-Host "   [WARN] llama-server.exe not found in $LlamaDir" }

Remove-Item $TempDir -Recurse -Force -ErrorAction SilentlyContinue
Write-Host "`nDone!"
