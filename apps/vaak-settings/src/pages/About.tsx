// About & Software Update (Option A): brand identity ("Made with ♥ in Bengaluru, Karnataka, India"),
// in-app GitHub Releases updater with SHA-256 verification, and `About / Release history` sub-page.
import { useEffect } from "react";
import {
  ArrowSquareOut, ChevronRight, Download, FolderOpen, Heart, RotateCw, TriangleAlert,
} from "@/components/icons";
import { useBridge, type ReleaseInfo } from "@/data";
import { useLoad } from "@/lib/use";
import {
  runApplyUpdate, runUpdateCheck, runUpdateDownload, setAutoCheckUpdates, setIncludePrerelease,
  useUpdater,
} from "@/lib/updater";
import { Group, Row } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { VaakWordmark } from "@/components/wordmark";
import type { PageId } from "@/components/shell";

const REPO_URL = "https://github.com/amlan-pattnayak/vaak";

function VaakMark({ size = 48 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 1024 1024"
      aria-label="vaak emblem"
      className="shrink-0 block rounded-[11px]"
      style={{ boxShadow: "0 4px 14px rgb(0 0 0 / 0.24), 0 0 0 1px rgb(255 255 255 / 0.08)" }}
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

/** Pulls clean bullet points out of a GitHub Release markdown body. */
function releaseBullets(body: string, max = 6): string[] {
  const lines = body
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => /^[-*•]\s+/.test(l))
    .map((l) =>
      l
        .replace(/^[-*•]\s+/, "")
        .replace(/\*\*([^*]+)\*\*/g, "$1")
        .replace(/`([^`]+)`/g, "$1")
        .trim(),
    )
    .filter(Boolean);
  if (lines.length > 0) return lines.slice(0, max);
  const plain = body
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith("#") && !l.startsWith("```"));
  return plain.slice(0, 3);
}

function formatDate(iso: string): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
}

function formatCheckedAt(epochStr?: string): string {
  if (!epochStr) return "Not checked yet";
  const secs = Number(epochStr);
  if (!Number.isFinite(secs) || secs <= 0) return "Checked recently";
  const diff = Math.max(0, Math.floor(Date.now() / 1000) - secs);
  if (diff < 60) return "Checked just now";
  const mins = Math.floor(diff / 60);
  if (mins < 60) return `Checked ${mins}m ago`;
  const hrs = Math.floor(mins / 60);
  return `Checked ${hrs}h ago`;
}

export function About({
  sub,
  go,
  onReplayWelcome,
}: {
  sub?: string;
  go: (p: PageId, sub?: string) => void;
  onReplayWelcome: () => void;
}) {
  const b = useBridge();
  const [about] = useLoad((x) => x.about());
  const upd = useUpdater();

  // Trigger a check automatically on first visit if we don't have a result yet.
  useEffect(() => {
    if (!upd.result && !upd.checking && !upd.checkError) {
      runUpdateCheck(b, upd.includePrerelease).catch(() => {});
    }
  }, [b]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!about) return <PageSkeleton title="About" groups={[3, 4]} />;

  const currentVersion = upd.result?.currentVersion ?? about.version;

  if (sub === "releases") {
    const releases = upd.result?.releases ?? [];
    return (
      <>
        <header className="flex items-start justify-between gap-4">
          <div>
            <h1 className="page-title flex items-center gap-2">
              <button
                type="button"
                className="text-subtle-foreground hover:text-foreground transition-colors"
                onClick={() => go("about")}
              >
                About
              </button>
              <span className="text-subtle-foreground font-normal">/</span>
              <span>Release history</span>
            </h1>
            <p className="mt-1.5 text-sm text-muted-foreground">
              Published releases from GitHub, newest first.
            </p>
          </div>
          <Button
            variant="outline"
            size="sm"
            disabled={upd.checking}
            onClick={() => runUpdateCheck(b, upd.includePrerelease)}
          >
            <RotateCw className={upd.checking ? "size-3.5 animate-spin" : "size-3.5"} weight="bold" />
            {upd.checking ? "Checking…" : "Check now"}
          </Button>
        </header>

        <Group label="Releases">
          {upd.checkError ? (
            <div className="row">
              <TriangleAlert className="row-icon" />
              <div className="flex-1 min-w-0">
                <div className="row-title">Could not load release history</div>
                <div className="row-sub">{upd.checkError}</div>
              </div>
              <Button variant="outline" size="sm" onClick={() => runUpdateCheck(b, upd.includePrerelease)}>
                Try again
              </Button>
            </div>
          ) : releases.length === 0 ? (
            <div className="row">
              <div className="flex-1 min-w-0">
                <div className="row-title">No GitHub Releases published yet</div>
                <div className="row-sub">
                  You are running <span className="font-mono">v{currentVersion}</span>. Once releases are published on GitHub, every version and its changelog will appear here.
                </div>
              </div>
            </div>
          ) : (
            releases.map((rel: ReleaseInfo, idx: number) => {
              const isInstalled = rel.version === currentVersion;
              const isLatest = idx === 0;
              const bullets = releaseBullets(rel.body, 8);
              return (
                <div key={rel.tag} className="rel-row">
                  <div className="rel-meta">
                    <span className="rel-ver">{rel.tag}</span>
                    {rel.publishedAt && <span className="rel-date">{formatDate(rel.publishedAt)}</span>}
                    <div className="flex flex-wrap gap-1 mt-1">
                      {isLatest && <span className="hw-chip text-level">Latest</span>}
                      {isInstalled && <span className="hw-chip">Installed</span>}
                      {rel.prerelease && <span className="hw-chip">Alpha</span>}
                    </div>
                  </div>
                  <div className="rel-notes">
                    <div className="flex items-center justify-between gap-2">
                      <strong className="text-foreground font-medium">{rel.name}</strong>
                      <button
                        type="button"
                        className="text-xs text-subtle-foreground hover:text-foreground inline-flex items-center gap-1"
                        onClick={() => b.openExternalUrl(rel.htmlUrl)}
                      >
                        GitHub
                        <ArrowSquareOut className="size-3" weight="bold" />
                      </button>
                    </div>
                    {bullets.length > 0 ? (
                      <ul>
                        {bullets.map((line, i) => (
                          <li key={i}>{line}</li>
                        ))}
                      </ul>
                    ) : (
                      <p className="mt-1 text-xs text-subtle-foreground">No release notes provided.</p>
                    )}
                  </div>
                </div>
              );
            })
          )}
        </Group>
      </>
    );
  }

  const latest = upd.result?.latest;
  const hasUpdate = Boolean(upd.result?.updateAvailable && latest);
  const dlState = upd.progress?.state;
  const isDownloading = dlState === "downloading" || dlState === "verifying";
  const isReady = dlState === "ready" && upd.progress?.tag === latest?.tag;
  const latestBullets = latest ? releaseBullets(latest.body, 5) : [];
  const releaseCount = upd.result?.releases.length ?? 0;

  return (
    <>
      <div className="about-hero">
        <div className="flex items-center gap-4 min-w-0">
          <VaakMark size={48} />
          <div className="min-w-0">
            <div className="flex items-center gap-2.5 flex-wrap">
              <VaakWordmark height={19} />
              <span className="hw-chip">v{currentVersion}</span>
            </div>
            <div className="mt-1.5 inline-flex items-center gap-1.5 text-[13px] font-medium text-muted-foreground">
              <span>Made with</span>
              <Heart
                weight="fill"
                className="size-3.5 text-[var(--vaak-live)] shrink-0 translate-y-[0.5px]"
                aria-label="love"
              />
              <span>in Bengaluru, Karnataka, India</span>
            </div>
          </div>
        </div>
        <span className="text-xs text-muted-foreground text-right shrink-0 leading-snug">
          Private voice dictation
          <br />
          for Windows 11 &amp; WSL2
        </span>
      </div>

      <Group label="Software update">
        <div className="p-3">
          <div className="update-panel">
            {isReady && latest ? (
              <>
                <div className="update-panel-top">
                  <div className="flex-1 min-w-0 flex flex-col gap-0.5">
                    <span className="row-title flex items-center gap-2">
                      <span className="status-dot-ok" aria-hidden />
                      {latest.tag} is ready to install
                    </span>
                    <span className="row-sub">
                      SHA-256 verified. Restarting updates vaak and reopens Settings automatically.
                    </span>
                  </div>
                  <Button
                    variant="primary"
                    size="sm"
                    disabled={upd.applying}
                    onClick={() => runApplyUpdate(b, latest.tag)}
                  >
                    {upd.applying ? "Restarting…" : "Restart & update"}
                  </Button>
                </div>
                <div className="onboard-progress">
                  <div className="onboard-progress-fill is-done" style={{ width: "100%" }} />
                </div>
              </>
            ) : isDownloading && upd.progress ? (
              <>
                <div className="update-panel-top">
                  <div className="flex-1 min-w-0 flex flex-col gap-0.5">
                    <span className="row-title flex items-center gap-2">
                      <span className="tally-lamp-warm" aria-hidden />
                      {upd.progress.stage}
                    </span>
                    <span className="row-sub font-mono text-xs">
                      {upd.progress.pct}% · {upd.progress.doneMb} / {upd.progress.totalMb} MB
                    </span>
                  </div>
                  <Button variant="outline" size="sm" disabled>
                    {dlState === "verifying" ? "Verifying…" : "Downloading…"}
                  </Button>
                </div>
                <div className="onboard-progress">
                  <div
                    className="onboard-progress-fill sweeping"
                    style={{ width: `${upd.progress.pct}%` }}
                  />
                </div>
              </>
            ) : hasUpdate && latest ? (
              <>
                <div className="update-panel-top">
                  <div className="flex-1 min-w-0 flex flex-col gap-0.5">
                    <span className="row-title flex items-center gap-2 flex-wrap">
                      <span className="inline-block size-[7px] rounded-full bg-primary shrink-0" aria-hidden />
                      Update available
                      <span className="hw-chip">{latest.tag}</span>
                    </span>
                    <span className="row-sub">
                      {latest.zipSizeMb > 0 ? `${latest.zipSizeMb} MB download · ` : ""}
                      Verified with SHA-256 · Preserves all models, dictionary, and settings
                    </span>
                  </div>
                  <Button
                    variant="primary"
                    size="sm"
                    onClick={() => runUpdateDownload(b, latest)}
                  >
                    <Download className="size-3.5" weight="bold" />
                    Download &amp; install
                  </Button>
                </div>
                {upd.progress?.state === "error" && upd.progress.error && (
                  <div className="text-xs text-foreground flex items-center gap-1.5">
                    <TriangleAlert className="size-3.5 shrink-0" weight="bold" />
                    <span>{upd.progress.error}</span>
                  </div>
                )}
                {latestBullets.length > 0 && (
                  <div className="changelog-box">
                    <strong className="text-foreground font-medium">What’s new in {latest.tag}</strong>
                    <ul>
                      {latestBullets.map((line, i) => (
                        <li key={i}>{line}</li>
                      ))}
                    </ul>
                  </div>
                )}
              </>
            ) : upd.checkError ? (
              <div className="update-panel-top">
                <div className="flex-1 min-w-0 flex flex-col gap-0.5">
                  <span className="row-title flex items-center gap-2">
                    <TriangleAlert className="size-3.5 shrink-0" weight="bold" />
                    Couldn’t check for updates
                  </span>
                  <span className="row-sub">{upd.checkError}</span>
                </div>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={upd.checking}
                  onClick={() => runUpdateCheck(b, upd.includePrerelease)}
                >
                  Try again
                </Button>
              </div>
            ) : (
              <div className="update-panel-top">
                <div className="flex-1 min-w-0 flex flex-col gap-0.5">
                  <span className="row-title flex items-center gap-2">
                    <span className="status-dot-ok" aria-hidden />
                    {upd.checking ? "Checking for updates…" : "vaak is up to date"}
                  </span>
                  <span className="row-sub">
                    Running <span className="font-mono">v{currentVersion}</span> ·{" "}
                    {upd.checking ? "Contacting GitHub Releases" : formatCheckedAt(upd.result?.checkedAt)}
                  </span>
                </div>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={upd.checking}
                  onClick={() => runUpdateCheck(b, upd.includePrerelease)}
                >
                  <RotateCw className={upd.checking ? "size-3.5 animate-spin" : "size-3.5"} weight="bold" />
                  {upd.checking ? "Checking…" : "Check for updates"}
                </Button>
              </div>
            )}
          </div>
        </div>

        <button
          type="button"
          className="row row-button w-full text-left"
          onClick={() => go("about", "releases")}
        >
          <span className="flex min-w-0 flex-1 flex-col gap-0.5">
            <span className="row-title">Release history</span>
            <span className="row-sub">See what changed in every version of vaak.</span>
          </span>
          <span className="row-value flex items-center gap-1.5">
            <span>{releaseCount > 0 ? `${releaseCount} ${releaseCount === 1 ? "release" : "releases"}` : "View log"}</span>
            <ChevronRight className="size-3.5 text-subtle-foreground" weight="bold" />
          </span>
        </button>

        <Row
          title="Include alpha & beta updates"
          sub="Receive early alpha builds as soon as they are published."
          control={
            <Switch
              aria-label="Include alpha & beta updates"
              checked={upd.includePrerelease}
              onCheckedChange={(v) => {
                setIncludePrerelease(v);
                runUpdateCheck(b, v).catch(() => {});
              }}
            />
          }
        />

        <Row
          title="Check automatically on launch"
          sub="Quietly checks GitHub Releases when Settings opens. Never downloads without asking."
          control={
            <Switch
              aria-label="Check automatically on launch"
              checked={upd.autoCheck}
              onCheckedChange={setAutoCheckUpdates}
            />
          }
        />
      </Group>

      <Group label="Resources">
        <Row
          title="GitHub repository"
          sub={<span className="font-mono text-xs">github.com/amlan-pattnayak/vaak</span>}
          control={
            <Button variant="ghost" size="sm" onClick={() => b.openExternalUrl(REPO_URL)}>
              <ArrowSquareOut className="size-3.5" weight="bold" />
              Open
            </Button>
          }
        />
        <Row
          title="Replay welcome tour"
          sub="Revisit the 4-part walkthrough of hotkeys, modes, dictionary, and voice edits."
          control={
            <Button variant="outline" size="sm" onClick={onReplayWelcome}>
              Replay tour
            </Button>
          }
        />
        <Row
          title="Settings folder"
          sub={<span className="font-mono text-xs">{about.configDir}</span>}
          control={
            <Button variant="ghost" size="sm" onClick={() => b.openFolder(about.configDir)}>
              <FolderOpen className="size-3.5" weight="bold" />
              Open
            </Button>
          }
        />
        <Row
          title="Open-source license"
          sub="MIT License. Built with Rust, Tauri, Whisper, ONNX Runtime, and Phosphor Icons."
          value={<span className="hw-chip">MIT</span>}
        />
      </Group>
    </>
  );
}
