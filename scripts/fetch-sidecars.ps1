<#
.SYNOPSIS
  Downloads and extracts prebuilt Windows CUDA 12.4 binaries for whisper-server.exe and llama-server.exe
  into separate subfolders under %APPDATA%\vaak\bin\ so their ggml*.dll files never collide.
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

function Download-And-Extract {
    param([string]$Url, [string]$ZipName, [string]$DestDir)
    $ZipPath = Join-Path $TempDir $ZipName
    Write-Host "   [GET]     $ZipName"
    Invoke-WebRequest -Uri $Url -OutFile $ZipPath
    Write-Host "   [EXTRACT] -> $DestDir"
    Expand-Archive -Path $ZipPath -DestinationPath $DestDir -Force
    Remove-Item $ZipPath -Force
}

Write-Host "1) Fetching latest ggml-org/whisper.cpp Windows CUDA 12.4 release..."
$whisperRel = Invoke-RestMethod -Uri "https://api.github.com/repos/ggml-org/whisper.cpp/releases/latest" -Headers @{ "User-Agent" = "vaak-setup" }
$whisperAsset = $whisperRel.assets | Where-Object { $_.name -match "win.*cuda-12.*x64\.zip$" -or $_.name -match "cublas-12.*x64\.zip$" } | Select-Object -First 1
if (-not $whisperAsset) {
    $whisperAsset = $whisperRel.assets | Where-Object { $_.name -match "cuda.*x64\.zip$" } | Select-Object -First 1
}
if (-not $whisperAsset) {
    throw "Could not find a Windows CUDA x64 zip in whisper.cpp latest release ($($whisperRel.tag_name)). Download manually from https://github.com/ggml-org/whisper.cpp/releases"
}
Download-And-Extract -Url $whisperAsset.browser_download_url -ZipName $whisperAsset.name -DestDir $WhisperDir

Write-Host "`n2) Fetching latest ggml-org/llama.cpp Windows CUDA 12.4 release + cudart DLLs..."
$llamaRel = Invoke-RestMethod -Uri "https://api.github.com/repos/ggml-org/llama.cpp/releases/latest" -Headers @{ "User-Agent" = "vaak-setup" }
$llamaAsset = $llamaRel.assets | Where-Object { $_.name -match "^llama-.*-bin-win-cuda-12\.4-x64\.zip$" } | Select-Object -First 1
$cudartAsset = $llamaRel.assets | Where-Object { $_.name -match "^cudart-llama-bin-win-cuda-12\.4-x64\.zip$" } | Select-Object -First 1
if (-not $llamaAsset) {
    $llamaAsset = $llamaRel.assets | Where-Object { $_.name -match "^llama-.*-bin-win-cuda-.*-x64\.zip$" } | Select-Object -First 1
}
if (-not $llamaAsset) {
    throw "Could not find a Windows CUDA x64 zip in llama.cpp latest release ($($llamaRel.tag_name)). Download manually from https://github.com/ggml-org/llama.cpp/releases"
}
Download-And-Extract -Url $llamaAsset.browser_download_url -ZipName $llamaAsset.name -DestDir $LlamaDir
if ($cudartAsset) {
    Download-And-Extract -Url $cudartAsset.browser_download_url -ZipName $cudartAsset.name -DestDir $LlamaDir
    # Also copy cudart/cublas DLLs into whisper dir if whisper needs them
    Get-ChildItem -Path $LlamaDir -Filter "cu*.dll" | Copy-Item -Destination $WhisperDir -Force
}

Write-Host "`n3) Verifying extracted binaries..."
$wExe = Get-ChildItem -Path $WhisperDir -Recurse -Filter "whisper-server.exe" | Select-Object -First 1
$lExe = Get-ChildItem -Path $LlamaDir -Recurse -Filter "llama-server.exe" | Select-Object -First 1

if ($wExe) { Write-Host "   [OK] whisper-server.exe -> $($wExe.FullName)" } else { Write-Host "   [WARN] whisper-server.exe not found in $WhisperDir" }
if ($lExe) { Write-Host "   [OK] llama-server.exe   -> $($lExe.FullName)" } else { Write-Host "   [WARN] llama-server.exe not found in $LlamaDir" }

Remove-Item $TempDir -Recurse -Force -ErrorAction SilentlyContinue
Write-Host "`nDone!"
