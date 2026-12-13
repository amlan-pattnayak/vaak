// Custom Tally Windows Installer & Uninstaller UI (hosted inside apps/vaak-installer Tauri v2 app).
// Uses the exact vendored Gesso Button & Rail Switch, Phosphor icons, व. mark, and VaakWordmark.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Check, Circle, Loader2, TriangleAlert } from "@/components/icons";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { VaakWordmark } from "@/components/wordmark";

type InstallEnv = {
  mode: "install" | "uninstall";
  version: string;
  installDir: string;
  alreadyInstalled: boolean;
  wslDetected: boolean;
  hasBridgePayload: boolean;
};

type InstallProgressEvent = {
  step: number;
  pct: number;
  label: string;
};

const isTauriEnv = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function VaakMark({ size = 44 }: { size?: number }) {
  const radius = size >= 40 ? 10 : 8;
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 1024 1024"
      aria-label="vaak emblem"
      style={{
        borderRadius: radius,
        flex: "none",
        display: "block",
        boxShadow: "0 2px 10px rgb(0 0 0 / 0.25), 0 0 0 1px rgb(255 255 255 / 0.08)",
      }}
    >
      <rect width="1024" height="1024" rx="228" fill="#16171a" />
      <path
        d="M601.29 334.62H508.81V722.81H601.29ZM485.36 358.32H664.57L659.58 289.19H480.37ZM216.98 358.32H630.5L625.36 289.19H212ZM256.23 547.65Q256.23 614.98 292.52 648.06Q328.82 681.14 394.35 681.14Q426.8 681.14 449.04 673.72Q471.28 666.29 484.91 652.04Q498.54 637.78 504.74 617.63H514.74L510.22 554Q504.04 578.63 483.05 591.26Q462.05 603.89 425.49 603.89Q387.47 603.89 369.55 589.87Q351.62 575.85 351.62 544.54V541.33Q351.62 511.02 369.12 496.74Q386.61 482.45 422.52 482.45Q436.7 482.45 449.21 483.68Q461.72 484.9 473.06 487.53L466.85 414.65Q451.88 410.76 435.09 408.74Q418.3 406.72 398.89 406.72Q328.75 406.72 292.49 439.97Q256.23 473.22 256.23 540.5Z"
        fill="#fbfbfc"
      />
      <circle cx="753.5" cy="664.3" r="58.5" fill="#d9342a" />
    </svg>
  );
}

const DEFAULT_ENV: InstallEnv = {
  mode: "install",
  version: "0.1.0-alpha.1",
  installDir: "C:\\Users\\user\\AppData\\Local\\vaak",
  alreadyInstalled: false,
  wslDetected: true,
  hasBridgePayload: true,
};

export function InstallerApp() {
  const [env, setEnv] = useState<InstallEnv | null>(isTauriEnv ? null : DEFAULT_ENV);
  const [installDir, setInstallDir] = useState(DEFAULT_ENV.installDir);
  const [autostart, setAutostart] = useState(true);
  const [installWsl, setInstallWsl] = useState(true);
  const [removeUserData, setRemoveUserData] = useState(false);

  const [phase, setPhase] = useState<"ready" | "working" | "done" | "error">("ready");
  const [activeStep, setActiveStep] = useState(0);
  const [pct, setPct] = useState(0);
  const [errMsg, setErrMsg] = useState<string | null>(null);

  useEffect(() => {
    if (!isTauriEnv) return;
    invoke<InstallEnv>("get_install_env")
      .then((res) => {
        setEnv(res);
        setInstallDir(res.installDir);
        setInstallWsl(res.wslDetected && res.hasBridgePayload);
      })
      .catch(() => setEnv(DEFAULT_ENV))
      .finally(() => {
        requestAnimationFrame(() => {
          invoke("show_window").catch(() => {});
        });
      });

    let unlisten: (() => void) | undefined;
    listen<InstallProgressEvent>("vaak:install-progress", (e) => {
      setActiveStep(e.payload.step);
      setPct(e.payload.pct);
    }).then((u) => {
      unlisten = u;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  if (!env) return null;

  const isUninstall = env.mode === "uninstall";
  const steps = installWsl && env.wslDetected && env.hasBridgePayload
    ? [
        "Stopping any running vaak processes",
        "Extracting daemon, Settings & ONNX runtime",
        "Creating Start Menu shortcut & uninstaller",
        "Installing WSL2 bridge (~/.local/bin/vaak-bridge)",
      ]
    : [
        "Stopping any running vaak processes",
        "Extracting daemon, Settings & ONNX runtime",
        "Creating Start Menu shortcut & uninstaller",
      ];

  const handlePickDir = async () => {
    if (!isTauriEnv) return;
    const picked = await invoke<string | null>("pick_install_dir", { current: installDir }).catch(() => null);
    if (picked) setInstallDir(picked);
  };

  const handleInstall = async () => {
    setPhase("working");
    setErrMsg(null);
    setActiveStep(0);
    setPct(8);
    try {
      await invoke("run_install", {
        installDir,
        autostart,
        installWslBridge: installWsl && env.wslDetected && env.hasBridgePayload,
      });
      setPct(100);
      setActiveStep(steps.length);
      setPhase("done");
    } catch (err) {
      setErrMsg(err instanceof Error ? err.message : String(err));
      setPhase("error");
    }
  };

  const handleUninstall = async () => {
    setPhase("working");
    setErrMsg(null);
    setPct(35);
    try {
      await invoke("run_uninstall", {
        installDir,
        removeUserData,
      });
      setPct(100);
      setPhase("done");
    } catch (err) {
      setErrMsg(err instanceof Error ? err.message : String(err));
      setPhase("error");
    }
  };

  const handleOpenSettings = async () => {
    if (isTauriEnv) {
      await invoke("launch_vaak_settings", { installDir }).catch(() => {});
      await invoke("close_window").catch(() => {});
    }
  };

  const handleClose = async () => {
    if (isTauriEnv) {
      await invoke("close_window").catch(() => {});
    }
  };

  return (
    <div className="h-full w-full flex flex-col bg-card text-foreground overflow-hidden select-none">
      {/* Main body */}
      <div className="flex-1 min-h-0 px-6 pt-6 pb-5 flex flex-col gap-5 overflow-hidden">
        {!isUninstall && phase === "ready" && (
          <>
            <div className="flex items-start gap-3.5">
              <VaakMark size={44} />
              <div className="min-w-0">
                <div className="flex items-center gap-2.5">
                  <VaakWordmark height={19} />
                  <span className="hw-chip">{env.version}</span>
                </div>
                <p className="mt-1.5 text-[13px] leading-snug text-muted-foreground">
                  Private voice dictation and editing for Windows 11. Runs on this PC by default.
                </p>
              </div>
            </div>

            <div className="border-t border-hairline">
              <div className="flex items-center justify-between gap-3.5 py-3 border-b border-hairline">
                <div className="min-w-0 flex flex-col gap-0.5">
                  <span className="text-[13.5px] font-medium text-foreground">Start with Windows</span>
                  <span className="text-xs text-subtle-foreground">
                    Keep vaak ready in the system tray when you sign in.
                  </span>
                </div>
                <Switch
                  aria-label="Start with Windows"
                  checked={autostart}
                  onCheckedChange={setAutostart}
                />
              </div>

              {env.hasBridgePayload && (
                <div className="flex items-center justify-between gap-3.5 py-3 border-b border-hairline">
                  <div className="min-w-0 flex flex-col gap-0.5">
                    <span className="text-[13.5px] font-medium text-foreground flex items-center gap-2 flex-wrap">
                      Install WSL2 terminal bridge
                      <span className="hw-chip">
                        {env.wslDetected ? "WSL2 detected" : "WSL2 not found"}
                      </span>
                    </span>
                    <span className="text-xs text-subtle-foreground">
                      Native paste into herdr, tmux, Zellij, and Neovim.
                    </span>
                  </div>
                  <Switch
                    aria-label="Install WSL2 terminal bridge"
                    checked={installWsl && env.wslDetected}
                    disabled={!env.wslDetected}
                    onCheckedChange={setInstallWsl}
                  />
                </div>
              )}

              <div className="flex items-center justify-between gap-3.5 py-3 border-b border-hairline">
                <div className="min-w-0 flex flex-col gap-0.5">
                  <span className="text-[13.5px] font-medium text-foreground">Install folder</span>
                  <span
                    className="text-xs font-mono text-subtle-foreground truncate"
                    title={installDir}
                  >
                    {installDir}
                  </span>
                </div>
                <Button variant="outline" size="sm" onClick={handlePickDir}>
                  Change…
                </Button>
              </div>
            </div>
          </>
        )}

        {!isUninstall && phase === "working" && (
          <>
            <div className="flex items-center gap-3">
              <VaakMark size={34} />
              <div className="flex-1 min-w-0">
                <div className="flex items-baseline justify-between mb-2">
                  <span className="text-sm font-semibold text-foreground">Installing vaak…</span>
                  <span className="font-mono text-xs text-muted-foreground tabular-nums">{pct}%</span>
                </div>
                <div className="onboard-progress">
                  <div className="onboard-progress-fill sweeping" style={{ width: `${pct}%` }} />
                </div>
              </div>
            </div>

            <div className="flex flex-col gap-2.5 pt-1">
              {steps.map((label, idx) => {
                const done = idx < activeStep;
                const active = idx === activeStep;
                return (
                  <div
                    key={label}
                    className={`flex items-center gap-2.5 text-[12.5px] ${
                      active
                        ? "text-foreground font-medium"
                        : done
                          ? "text-muted-foreground"
                          : "text-subtle-foreground"
                    }`}
                  >
                    <span className="w-4 h-4 grid place-items-center shrink-0">
                      {done ? (
                        <Check className="size-3.5 text-level" weight="bold" />
                      ) : active ? (
                        <Loader2 className="size-3.5 text-foreground animate-spin" weight="bold" />
                      ) : (
                        <Circle className="size-3 text-subtle-foreground" />
                      )}
                    </span>
                    <span>{label}</span>
                  </div>
                );
              })}
            </div>
          </>
        )}

        {!isUninstall && phase === "done" && (
          <div className="flex flex-col gap-4">
            <div className="flex items-center gap-3.5 p-4 rounded-container bg-background border border-hairline">
              <span className="ready-callout-check" aria-hidden>
                <Check className="size-3.5" weight="bold" />
              </span>
              <div className="min-w-0 flex flex-col gap-0.5">
                <span className="text-sm font-semibold text-foreground">vaak is installed</span>
                <span className="text-xs text-subtle-foreground">
                  Click Open vaak to pick your speech model and test your microphone.
                </span>
              </div>
            </div>
            <p className="text-xs text-muted-foreground leading-relaxed m-0">
              Speech models (~574 MB) are downloaded on demand inside Settings so the installer stays small and fast.
            </p>
          </div>
        )}

        {isUninstall && phase === "ready" && (
          <>
            <div className="flex items-center gap-3">
              <VaakMark size={36} />
              <div className="min-w-0 flex flex-col gap-0.5">
                <span className="text-[15px] font-semibold text-foreground">Uninstall vaak</span>
                <span className="text-xs text-subtle-foreground">
                  Removes binaries, Start Menu shortcuts, and startup entry.
                </span>
              </div>
            </div>

            <div className="border-t border-hairline">
              <div className="flex items-center justify-between gap-3.5 py-3 border-b border-hairline">
                <div className="min-w-0 flex flex-col gap-0.5">
                  <span className="text-[13.5px] font-medium text-foreground">
                    Also remove models, dictionary, and settings
                  </span>
                  <span className="text-xs font-mono text-subtle-foreground">%APPDATA%\vaak</span>
                </div>
                <Switch
                  aria-label="Also remove models, dictionary, and settings"
                  checked={removeUserData}
                  onCheckedChange={setRemoveUserData}
                />
              </div>
            </div>
          </>
        )}

        {isUninstall && phase === "working" && (
          <div className="flex items-center gap-3 pt-4">
            <Loader2 className="size-4 text-foreground animate-spin" weight="bold" />
            <span className="text-sm font-medium text-foreground">Removing vaak…</span>
          </div>
        )}

        {isUninstall && phase === "done" && (
          <div className="flex items-center gap-3.5 p-4 rounded-container bg-background border border-hairline">
            <span className="ready-callout-check" aria-hidden>
              <Check className="size-3.5" weight="bold" />
            </span>
            <div className="min-w-0 flex flex-col gap-0.5">
              <span className="text-sm font-semibold text-foreground">vaak has been removed</span>
              <span className="text-xs text-subtle-foreground">
                {removeUserData
                  ? "App binaries and your saved models and settings were removed."
                  : "App binaries were removed. Your models and dictionary in %APPDATA%\\vaak were kept."}
              </span>
            </div>
          </div>
        )}

        {phase === "error" && (
          <div className="flex items-start gap-3 p-4 rounded-container bg-background border border-hairline">
            <TriangleAlert className="size-4 shrink-0 mt-0.5 text-foreground" weight="bold" />
            <div className="min-w-0 flex flex-col gap-1">
              <span className="text-sm font-semibold text-foreground">
                {isUninstall ? "Could not finish uninstalling" : "Could not finish installing"}
              </span>
              <span className="text-xs text-muted-foreground break-words">
                {errMsg ?? "An unexpected error occurred."}
              </span>
            </div>
          </div>
        )}
      </div>

      {/* Footer */}
      <div className="px-6 py-3.5 border-t border-hairline bg-background flex items-center justify-between gap-3">
        {!isUninstall && phase === "ready" && (
          <>
            <span className="text-[11.5px] text-subtle-foreground">
              Per-user install · ~90 MB · No admin required
            </span>
            <Button variant="primary" size="sm" onClick={handleInstall}>
              {env.alreadyInstalled ? "Update vaak" : "Install vaak"}
            </Button>
          </>
        )}

        {!isUninstall && phase === "working" && (
          <>
            <span className="text-[11.5px] font-mono text-subtle-foreground truncate">{installDir}</span>
            <Button variant="outline" size="sm" disabled>
              Installing…
            </Button>
          </>
        )}

        {!isUninstall && phase === "done" && (
          <>
            <Button variant="ghost" size="sm" onClick={handleClose}>
              Close
            </Button>
            <Button variant="primary" size="sm" onClick={handleOpenSettings}>
              Open vaak
            </Button>
          </>
        )}

        {isUninstall && phase === "ready" && (
          <>
            <Button variant="ghost" size="sm" onClick={handleClose}>
              Cancel
            </Button>
            <Button variant="primary" size="sm" onClick={handleUninstall}>
              Uninstall
            </Button>
          </>
        )}

        {isUninstall && phase === "working" && (
          <>
            <span className="text-[11.5px] text-subtle-foreground">Cleaning up files and shortcuts…</span>
            <Button variant="outline" size="sm" disabled>
              Removing…
            </Button>
          </>
        )}

        {isUninstall && phase === "done" && (
          <>
            <span className="text-[11.5px] text-subtle-foreground">You can close this window.</span>
            <Button variant="primary" size="sm" onClick={handleClose}>
              Close
            </Button>
          </>
        )}

        {phase === "error" && (
          <>
            <Button variant="ghost" size="sm" onClick={handleClose}>
              Close
            </Button>
            <Button
              variant="primary"
              size="sm"
              onClick={isUninstall ? handleUninstall : handleInstall}
            >
              Try again
            </Button>
          </>
        )}
      </div>
    </div>
  );
}
