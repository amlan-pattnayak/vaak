<#
.SYNOPSIS
  Bootstraps %APPDATA%\vaak with default configs and downloads local Phase 1 models (~1.8 GB total).
.DESCRIPTION
  Run from Windows PowerShell inside the vaak repo root:
    powershell -ExecutionPolicy Bypass -File .\scripts\fetch-models.ps1
#>

$ErrorActionPreference = "Stop"

$VaakRoot = Join-Path $env:APPDATA "vaak"
$ModelsDir = Join-Path $VaakRoot "models"
$BinDir = Join-Path $VaakRoot "bin"
$ModesDir = Join-Path $VaakRoot "modes"
$PluginsDir = Join-Path $VaakRoot "plugins"

New-Item -ItemType Directory -Force -Path $ModelsDir, $BinDir, $ModesDir, $PluginsDir | Out-Null

Write-Host "1) Seeding default configs in $VaakRoot (without overwriting existing files)..."
if (-not (Test-Path (Join-Path $VaakRoot "config.toml"))) {
    Copy-Item ".\defaults\config.toml" (Join-Path $VaakRoot "config.toml")
}
if (-not (Test-Path (Join-Path $VaakRoot "dictionary.toml"))) {
    Copy-Item ".\defaults\dictionary.toml" (Join-Path $VaakRoot "dictionary.toml")
}
Get-ChildItem ".\defaults\modes\*.toml" | ForEach-Object {
    $dest = Join-Path $ModesDir $_.Name
    if (-not (Test-Path $dest)) {
        Copy-Item $_.FullName $dest
    }
}
if (Test-Path ".\defaults\plugins") {
    Get-ChildItem ".\defaults\plugins\*.toml" | ForEach-Object {
        $dest = Join-Path $PluginsDir $_.Name
        if (-not (Test-Path $dest)) {
            Copy-Item $_.FullName $dest
        }
    }
}

$Downloads = @(
    @{
        Name = "ggml-large-v3-turbo-q5_0.bin (~580 MB)"
        Url  = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin"
        Dest = Join-Path $ModelsDir "ggml-large-v3-turbo-q5_0.bin"
    },
    @{
        Name = "Qwen3-1.7B-Q4_K_M.gguf (~1.2 GB)"
        Url  = "https://huggingface.co/unsloth/Qwen3-1.7B-GGUF/resolve/main/Qwen3-1.7B-Q4_K_M.gguf"
        Dest = Join-Path $ModelsDir "Qwen3-1.7B-Q4_K_M.gguf"
    },
    @{
        Name = "silero_vad_v5.onnx (~2.2 MB)"
        Url  = "https://github.com/snakers4/silero-vad/raw/master/src/silero_vad/data/silero_vad.onnx"
        Dest = Join-Path $ModelsDir "silero_vad_v5.onnx"
    }
)

Write-Host "`n2) Downloading local models into $ModelsDir..."
foreach ($item in $Downloads) {
    if (Test-Path $item.Dest) {
        Write-Host "   [SKIP] Already exists: $($item.Name)"
    } else {
        Write-Host "   [GET]  $($item.Name)"
        Invoke-WebRequest -Uri $item.Url -OutFile $item.Dest
    }
}

Write-Host "`n3) Next step — CUDA sidecar binaries:"
Write-Host "   Place prebuilt Windows CUDA binaries into $BinDir :"
Write-Host "   - whisper-server.exe  (from https://github.com/ggml-org/whisper.cpp/releases)"
Write-Host "   - llama-server.exe    (from https://github.com/ggml-org/llama.cpp/releases)"
Write-Host "`nDone! Run 'cargo run --bin vaak -- doctor' to verify."
