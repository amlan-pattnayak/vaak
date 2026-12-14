# Security Policy

## Local-First Privacy Model

- **Offline by default:** Everyday dictation runs locally on your PC using `whisper-server` or `vaak-stt-onnx` with zero external network calls.
- **Opt-in cloud providers:** Cloud STT and LLM providers are disabled by default. When you configure a provider, API keys are stored in **Windows Credential Manager** (Windows) or **Secret Service / `libsecret`** (Linux) via the OS native keyring (never written to plaintext `config.toml`) and isolated on a screen-share-safe sub-page.
- **Clipboard hygiene:** Temporary clipboard writes used to paste dictations set Windows clipboard history (`Win+V`) and Cloud Clipboard exclusion flags, and restore prior clipboard text afterward.
- **Shell safety:** `shell-translate` (`SHELL` mode) enforces `never_auto_execute = true` so spoken shell commands are never automatically submitted with Enter.
- **Verified updates:** Release builds publish `SHA256SUMS.txt`, and the in-app updater, PowerShell installer, and Linux `scripts/install.sh` installer verify SHA-256 checksums before extracting or replacing binaries.
- **Redacted diagnostics:** **Settings → Diagnostics → Copy a report** uses an allowlist filter to omit dictation transcripts and audio from exported logs.

## Supported Versions

| Version | Supported |
| :--- | :--- |
| `0.1.x` / `0.2.x` (Alpha) | Active development (`main`) |

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately via **GitHub Security Advisories** (`Security` tab -> `Report a vulnerability` on `amlan-pattnayak/vaak`). Include:
- Affected component (`vaak.exe`, `vaak-settings.exe`, `vaak-setup-x64.exe`, `vaak-bridge`, or plugin engine)
- Steps to reproduce or proof of concept
- Potential impact

You will receive an acknowledgement within 72 hours and updates as a fix is prepared.
