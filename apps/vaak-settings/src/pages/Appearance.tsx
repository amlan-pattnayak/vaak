// Appearance: the window's theme, and the pill. The pill is shown as itself in a plain frame standing for your screen,
// at the edge you choose, with the details you choose; the frame is the only drawing here.
import { Monitor, Moon, Sun } from "@/components/icons";
import { useBridge, type PillSettings } from "@/data";
import { useLoad } from "@/lib/use";
import { useAppearance, type Appearance as Theme } from "@/lib/appearance";
import { useSim } from "@/lib/sim";
import { direction } from "@/lib/direction";
import { Group, PageHeader, Row } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { Choice } from "@/components/choice";
import { Segmented } from "@/components/segmented";
import { Pill } from "@/components/pill";
import { Switch } from "@/components/ui/switch";

const THEMES: { value: Theme; label: string; icon: typeof Sun }[] = [
  { value: "auto", label: "Auto", icon: Monitor }, { value: "light", label: "Light", icon: Sun }, { value: "dark", label: "Dark", icon: Moon },
];

export function Appearance() {
  const b = useBridge();
  const [theme, setTheme] = useAppearance();
  const [p, setP] = useLoad((x) => x.pill());
  const sim = useSim();
  if (!p) return <PageSkeleton title="Appearance" groups={[1, 5]} />;
  const save = (next: PillSettings) => { setP(next); b.setPill(next); };
  const live = sim.phase === "listening" || sim.phase === "warming";

  return (
    <>
      <PageHeader title="Appearance" />

      <Group label="This window">
        <Row title="Theme" sub={theme === "auto" ? "Follows Windows: light by day, dark if Windows is dark." : `Always ${theme}.`}
          control={<Segmented id="theme-page" label="Theme" value={theme} onValueChange={(v) => setTheme(v as Theme)} className="w-[252px]"
            options={THEMES.map((t) => ({ value: t.value, name: `${t.label} theme`, label: <><t.icon className="size-4" />{t.label}</> }))} />} />
      </Group>

      <Group label="The pill" note="The pill always shows while you dictate, and never takes the keyboard from the app you're typing in.">
        <div className="pill-screen" data-pos={p.position} aria-label={`Preview: the ${p.theme} pill at the ${p.position} of the screen`}>
          <Pill variant={direction} theme={p.theme} phase={live ? sim.phase : "listening"} level={live ? sim.level : 0.55}
            target={p.showApp ? "nvim" : undefined} mode={p.showMode ? "PROSE" : undefined} />
        </div>
        <Row title="Theme" sub={p.theme === "light" ? "Light ceramic pill. Configured independently of this window's theme." : "Dark ceramic pill. Configured independently of this window's theme."}
          control={<Segmented id="pill-theme" label="Pill theme" value={p.theme} onValueChange={(v) => save({ ...p, theme: v as PillSettings["theme"] })} className="w-[180px]"
            options={[
              { value: "light", name: "Light pill", label: <><Sun className="size-4" />Light</> },
              { value: "dark", name: "Dark pill", label: <><Moon className="size-4" />Dark</> },
            ]} />} />
        <Row title="Where" sub={p.position === "bottom" ? "Just above the taskbar, in the middle." : "At the top of the screen, in the middle."}
          control={<Segmented id="pill-pos" label="Pill position" value={p.position} onValueChange={(v) => save({ ...p, position: v as PillSettings["position"] })} className="w-[180px]"
            options={[{ value: "bottom", label: "Bottom" }, { value: "top", label: "Top" }]} />} />
        <Row title="On which screen" sub="With two screens, the pill can follow you or stay put."
          control={<Choice label="On which screen" width={230} value={p.screen} onChange={(v) => save({ ...p, screen: v as PillSettings["screen"] })}
            items={[{ value: "typing", label: "The one you're typing on" }, { value: "main", label: "The main screen" }]} />} />
        <Row title="Show the app" sub="Where the words will land, such as nvim or Chrome."
          control={<Switch checked={p.showApp} onCheckedChange={(v) => save({ ...p, showApp: v })} aria-label="Show the app" />} />
        <Row title="Show the mode" sub="How the words will be tidied, such as Prose or Shell."
          control={<Switch checked={p.showMode} onCheckedChange={(v) => save({ ...p, showMode: v })} aria-label="Show the mode" />} />
      </Group>
    </>
  );
}
