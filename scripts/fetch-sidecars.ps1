<#
.SYNOPSIS
  Queries GitHub's live releases API for ggml-org/whisper.cpp and ggml-org/llama.cpp,
  checks your installed NVIDIA driver's max CUDA version via nvidia-smi, and downloads
  compatible Windows x64 GPU binaries into isolated subfolders under %APPDATA%\vaak\bin\.
.DESCRIPTION
  Run from Windows PowerShell:
    powershell -ExecutionPolicy Bypass -File .\scripts\fetch-sidecars.ps1
  Optional: force Vulkan (zero CUDA driver version issues):
    powershell -ExecutionPolicy Bypass -File .\scripts\fetch-sidecars.ps1 -Backend vulkan
#>
param(
    [ValidateSet("auto", "cuda", "vulkan")]
    [string]$Backend = "auto"
)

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

if ($Backend -eq "auto") {
    if ($MaxCuda -and $MaxCuda -ge [version]"12.4") {
        $Backend = "cuda"
    } else {
        Write-Host "[GPU] Driver CUDA ($MaxCuda) is below 12.4 — selecting Vulkan GPU backend (runs natively on RTX 4050 with zero CUDA DLL/driver mismatch)."
        Write-Host "      (Tip: update your NVIDIA driver to 550+ if you want CUDA 12.4+ builds instead.)"
        $Backend = "vulkan"
    }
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

function Pick-Compatible-CudaAsset {
    param($Assets, [string]$Pattern, [version]$MaxVer)
    $candidates = @()
    foreach ($a in $Assets) {
        if ($a.name -match $Pattern) {
            $vStr = $Matches[1]
            $vParts = $vStr.Split(".")
            $vNorm = [version]("$($vParts[0]).$($vParts[1])")
            if (-not $MaxVer -or $vNorm -le $MaxVer) {
                $candidates += [PSCustomObject]@{ Asset = $a; Ver = $vNorm; RawVer = $vStr }
            }
        }
    }
    return $candidates | Sort-Object Ver -Descending | Select-Object -First 1
}

# 2. Fetch whisper.cpp latest release
Write-Host "`n1) Querying live ggml-org/whisper.cpp latest release..."
$whisperRel = Invoke-RestMethod -Uri "https://api.github.com/repos/ggml-org/whisper.cpp/releases/latest" -Headers @{ "User-Agent" = "vaak-setup" }
Write-Host "   Latest tag: $($whisperRel.tag_name)"

$whisperAsset = $null
if ($Backend -eq "cuda") {
    $pick = Pick-Compatible-CudaAsset -Assets $whisperRel.assets -Pattern "win.*cuda-([0-9]+\.[0-9]+(?:\.[0-9]+)?).*x64\.zip$" -MaxVer $MaxCuda
    if ($pick) { $whisperAsset = $pick.Asset }
}
if (-not $whisperAsset) {
    # Fallback: CUDA 11.8 (works on CUDA 12.3 driver) or Vulkan/BLAS x64
    $pick11 = Pick-Compatible-CudaAsset -Assets $whisperRel.assets -Pattern "(?:cuda|cublas)-([0-9]+\.[0-9]+(?:\.[0-9]+)?).*x64\.zip$" -MaxVer $MaxCuda
    if ($pick11) {
        $whisperAsset = $pick11.Asset
    } else {
        $whisperAsset = $whisperRel.assets | Where-Object { $_.name -match "win.*vulkan.*x64\.zip$" -or $_.name -match "whisper-bin-x64\.zip$" } | Select-Object -First 1
    }
}
if (-not $whisperAsset) {
    Write-Host "   Available assets:"
    $whisperRel.assets | ForEach-Object { Write-Host "     - $($_.name)" }
    throw "No compatible Windows x64 zip matched in whisper.cpp $($whisperRel.tag_name)."
}
Download-And-Extract -Url $whisperAsset.browser_download_url -ZipName $whisperAsset.name -DestDir $WhisperDir

# 3. Fetch llama.cpp latest release
Write-Host "`n2) Querying live ggml-org/llama.cpp latest release..."
$llamaRel = Invoke-RestMethod -Uri "https://api.github.com/repos/ggml-org/llama.cpp/releases/latest" -Headers @{ "User-Agent" = "vaak-setup" }
Write-Host "   Latest tag: $($llamaRel.tag_name)"

$llamaAsset = $null
$cudartAsset = $null
if ($Backend -eq "cuda") {
    $pick = Pick-Compatible-CudaAsset -Assets $llamaRel.assets -Pattern "^llama-.*-bin-win-cuda-([0-9]+\.[0-9]+)-x64\.zip$" -MaxVer $MaxCuda
    if ($pick) {
        $llamaAsset = $pick.Asset
        $cudartAsset = $llamaRel.assets | Where-Object { $_.name -eq "cudart-llama-bin-win-cuda-$($pick.RawVer)-x64.zip" } | Select-Object -First 1
    }
}
if (-not $llamaAsset) {
    $llamaAsset = $llamaRel.assets | Where-Object { $_.name -match "^llama-.*-bin-win-vulkan-x64\.zip$" } | Select-Object -First 1
}
if (-not $llamaAsset) {
    Write-Host "   Available Windows assets:"
    $llamaRel.assets | Where-Object { $_.name -match "win.*x64" } | ForEach-Object { Write-Host "     - $($_.name)" }
    throw "No compatible Windows x64 zip matched in llama.cpp $($llamaRel.tag_name)."
}
Download-And-Extract -Url $llamaAsset.browser_download_url -ZipName $llamaAsset.name -DestDir $LlamaDir
if ($cudartAsset) {
    Download-And-Extract -Url $cudartAsset.browser_download_url -ZipName $cudartAsset.name -DestDir $LlamaDir
}

# 4. Verify extracted executables
Write-Host "`n3) Verifying extracted binaries..."
$wExe = Get-ChildItem -Path $WhisperDir -Recurse -Filter "whisper-server.exe" | Select-Object -First 1
$lExe = Get-ChildItem -Path $LlamaDir -Recurse -Filter "llama-server.exe" | Select-Object -First 1

if ($wExe) { Write-Host "   [OK] whisper-server.exe -> $($wExe.FullName)" } else { Write-Host "   [WARN] whisper-server.exe not found in $WhisperDir" }
if ($lExe) { Write-Host "   [OK] llama-server.exe   -> $($lExe.FullName)" } else { Write-Host "   [WARN] llama-server.exe not found in $LlamaDir" }

Remove-Item $TempDir -Recurse -Force -ErrorAction SilentlyContinue
Write-Host "`nDone!"
