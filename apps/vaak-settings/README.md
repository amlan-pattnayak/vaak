# vaak-settings

**Design rules: [`DESIGN.md`](DESIGN.md).** Read it before changing anything visual.

The Tauri v2 + React + vendored Gesso settings window for `vaak` (`vaak-settings.exe` on Windows, `vaak-settings` on Linux; design rules in [`DESIGN.md`](DESIGN.md)).
Inside Tauri it uses the bridge from `createTauriBridge` (`src/data/tauri.ts`) to read/write the TOML files in `%APPDATA%\vaak\` (Windows) or `~/.config/vaak/` (Linux; `$XDG_CONFIG_HOME/vaak/` when that is set), store cloud provider keys in Windows Credential Manager or the Linux Secret Service, and talk to the daemon over `\\.\pipe\vaak-ipc` (Windows) or the Unix socket `$XDG_RUNTIME_DIR/vaak-ipc.sock` (Linux; `vaak-ipc-<user>.sock` in the temp folder when that variable is unset). In a plain browser (`pnpm dev`) it automatically falls back to `createMockBridge` (`src/data/mock.ts`) for rapid visual iteration.

## Run it

```bash
pnpm install
pnpm dev            # http://127.0.0.1:5181  (open from Windows Chrome: localhost:5181 forwards from WSL)
pnpm build          # dist/ with relative asset paths, ready for Tauri's custom protocol
```

- Pill review sheet (every state, capsule vs 16 px corners, light and dark wallpaper): `?view=pill`.
- Pages built: all eleven (Home, History, Modes, Dictionary, Input, Models, Privacy & cloud, Appearance, Diagnostics, Help & guide, About). Every page reads and writes through the `Bridge`; a change on one page reaches Home and the sidebar through `bridge.onChange`.
- Pages sheet: `?view=pages` (each page at its full length, half size, plus Modes without WSL, Models without a graphics card, Diagnostics with the speech engine stopped).
- Scenarios (mock-up only): `?s=first-run|downloading|no-gpu|speech-stopped|mic-missing|vaak-off|history-off|long|wsl-off|full|models-loading|sleeping|pack-problems` (default `ok`; the list is `SCENARIOS` in `src/data/mock.ts`), or the switcher at the bottom right (`?dock=0` hides it). Each scenario is its own mock vaak, so every page shows it.
- Unhappy-states sheet: `?view=states` (12 whole windows at half size). Meter sheet: `?view=meter`.
- `src/lib/issues.ts` turns vaak's status into issues; Home, the sidebar status line, the pill and Input all read from it.
- Hold **Right Alt** anywhere in the window (or "Hold to try" on Home) for a pretend dictation: the pill and the sidebar lamp go Getting ready → Listening → Writing → Pasted.
- Input → the hotkeys show as read-only key chips (Right Alt; Right Alt + Shift for structured; Ctrl + Right Alt for a voice command; double-tap Right Alt for hands-free; Esc to cancel), with a note that changing them isn't supported yet. vaak's keyboard hook has them fixed and reads only the double-tap window, which Input still sets. Rebinding returns once vaak reads `hotkeys.*` from config.toml.

## Structure

| Path | What |
| :--- | :--- |
| `src/data/bridge.ts` | **The one seam.** Every page reads/writes through `Bridge`. |
| `src/data/mock.ts` | Browser stand-in. Values follow `defaults/config.toml` and the default reference setup (clean-up off, 10 kept / audio for 5). The shipped app swaps in a Tauri-backed bridge in `src/data/index.ts`. |
| `src/components/pill.tsx` | The pill in HTML (both directions). The shipped pill is drawn by Rune in the vaak process. |
| `src/components/hotkey.tsx` | Hotkey chips (read-only). The keys shown are `HOTKEYS` in `src/data/bridge.ts`, the ones vaak's hook uses. |
| `src/components/ui/*`, `src/lib/utils.ts`, `styles/gesso*.css` | **Vendored Gesso** (see `styles/GESSO_SOURCE`). Don't edit; re-run `pnpm vendor:gesso` to refresh from `../../../../gesso`. |
| `styles/vaak-theme.css` | vaak's two directions over the vendored jacaranda theme; reserved colour roles (`--vaak-live`, `--vaak-level`, `--vaak-cloud`). |
| `src/lib/sim.ts` | Mock-up only: the pretend dictation. |

## Not checked yet

- Motion checked frame by frame: the accordion rows only (open 261 ms, close 220 ms, no overshoot). Unverified: pill width spring, warming pulse, processing sweep, sidebar collapse, chevron turn, dropdown open, and the Home stage (caret blink, key chip filling, sample text landing and fading).
- Checked as stills (2026-12-05): every unhappy state in dark at a 900×620 window (`?view=states&fw=900&fh=620`), and Home at 150% scaling (the laptop-panel case: 1920×1080 at 150% leaves about 1280×672, which a 1000×680 default window does not fit; size the Tauri window to fit there).
- CSP: set in `src-tauri/tauri.conf.json` (`default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:`), and window sized to `960×620` (fits 1080p @ 150%).

## Shipped in alpha (Slices A–E)

Wired live in `vaak-settings.exe`: Windows Credential Manager Groq key storage (`keyring`), `Ctrl+K` Quick Jump, grouped sidebar nav, single-row `Active setup` strip + live dictation test input on Home, History search/filters + spring-animated expansion, Models active stack + **Also rewrite everyday dictation** toggle (decoupled dictation vs on-demand AI), Modes precedence strip + **Voice actions (Plugins)** live toggles, unified expandable **Your words** Dictionary with 1–3 VAD voice samples + live **Test sentence** verification, frameless draggable `--answer` Explain popup, pill top/bottom position & show-app/show-mode switches, live mic level over named pipe, step-by-step live Diagnostics sweep, and distro-agnostic `vaak-bridge` WSL2 integration (`herdr`, `tmux`, `Zellij`, direct PTY).

Since then: the in-app model downloader with smaller speech models, the Windows installer (`apps/vaak-installer`, which also installs the WSL bridge), Phosphor SVG glyphs on the Rune pill, the Help & guide and About pages with the update check, and the pack tools under Modes → Voice actions ("Try a command", mistakes per pack and on Home, opening a pack file). Still unbuilt from the old list: the pill's "on which screen" choice is in Settings but the pill does not follow it yet (`OI-15`). Open work is tracked in [`docs/OPEN_ITEMS.md`](../../docs/OPEN_ITEMS.md) and the GitHub issues.
