# vaak settings: design decisions

These are the design decisions at the time of build for the settings window and the pill preview (2026-12-05). Each
rule carries its reason. Read this before changing anything visual in `apps/vaak-settings/`. If a change intentionally
updates a rule, update the rule here in the same commit.

Values live in code, and this document names where. Colours and radii are in `styles/vaak-theme.css`. Motion, rows
and the pill are in `src/index.css`. What vaak says is wrong lives in `src/lib/issues.ts`. Research and the options
that were turned down are in `../../../docs/05-ui-stack-and-design-research.md` (outside this repo).

## 1. What this app is

- **The window:** `vaak-settings.exe` is a separate Tauri v2 window. It is built with React, and with Gesso
  components that are vendored, not linked. It opens from the tray and exits when closed. The vaak process keeps the
  pill, the tray and the dictation pipeline, so closing settings leaves the tray running; only "Stop vaak" removes it.
  There is one settings window: "Open Settings…" while it's open brings it to the front (decision at the time of build,
  2026-12-09; `tauri-plugin-single-instance`, not for the `--answer` popup).
- **The seam:** every page reads and writes through `Bridge` (`src/data/bridge.ts`). Today a mock implements it
  (`src/data/mock.ts`, one mock per scenario); the shipped app implements it over Tauri. Pages never fake their own
  data, and a page that needs new data adds it to `Bridge` first.
- **One source of truth:** a change on one page reaches every view that shows it, through `bridge.onChange` and
  `useLoad` (`src/lib/use.ts`). Home's rows read settings from the bridge; they never hard-code "Off" or
  "Local only".
- **Mock-up only:** the scenario switcher, the `?view=` review sheets and `src/lib/sim.ts` (the pretend dictation)
  exist only in the mock-up.
  - In the shipped app, live state arrives over the pipe.
  - The components that show live state stay the same.

## 2. Shape

- **Layout:** a sidebar of plain pages beside one centred column, about 700 px. Each page does one job. Complex
  multi-panel layouts were rejected during design, so keep plain rows on plain pages.
- **The sidebar collapses** to a 60 px icon rail.
  - A button at the top and Ctrl+B both toggle it, and the choice is remembered (`vaak:sidebar`).
  - In the rail, every control stays usable. Page names show as tooltips, the status line shrinks to its mark (the
    whole line becomes its tooltip), and the theme becomes one button that cycles through the three themes.
  - The status mark never borrows a theme icon: paused (models unloaded after idling; the line reads "Paused · idle") is the strips' grey ring, not a moon, because a moon above
    the dark-theme button read as a second theme switcher. The stage's pill shows the same ring, "Paused · wakes when you dictate": it said
    "Ready" beside the sidebar's ring and a graphics card at 0 GB, which read as a contradiction
    (decision at the time of build, 2026-12-10).
- **Home** starts with the stage. The stage is one centred column, read top to bottom:
  - what to do, with the hotkey as a key chip that fills while the key is held;
  - a text box where your words land when you dictate into it, with a "Try saying: …" prompt and "Another" beneath
    (the mock-up's hold-with-the-mouse control did not ship);
  - the pill, at the stage's bottom edge.

  After a try, the sample sentence appears whole, because vaak pastes and does not type. Nothing on the stage is
  drawn to look like a taskbar.
- **Home below the stage** (decision at the time of build, Option B, 2026-12-09): Home holds
  the daily things, each said once.
  - **Setup**, a group of rows with their switches on the right:
    - Microphone: a list.
    - Speech to text: a list of the local speech models that are ready on disk (Whisper, Parakeet and the others), plus "Get more models…", which opens Models. Choosing one
      saves it, and vaak reloads Whisper. The line says where it runs and how fast, or that it's paused or loading.
    - Clean-up: Off / This PC / Cloud. "Cloud", not "Groq": any cloud provider fits behind it (decision at the time of build, 2026-12-09).
      A choice that isn't set up shows but can't be picked, and its tooltip says why: Cloud needs an enabled cloud provider (Privacy &
      cloud), This PC needs the clean-up model's file or a local provider such as Ollama (decision at the time of build, 2026-12-09). If the current choice stops being set up it
      stays marked, and the others still move off it. Cloud's line names the provider, in amber.
    - Memory in use (also on Models, under the Active stack): two meters.
      - Graphics card: vaak's share (vaak and its model servers, by process id) shaded apart from other apps, like
        Memory, from the per-process counters Task Manager reads (nvidia-smi says N/A per program on Windows). One
        figure where the system can't say. The card's name sits under its own bar, at the right of the key.
      - Memory: this PC's memory in use, with vaak's share shaded apart (ink) from other apps (grey) on the same bar,
        and a key under it. Avoid phrasing like "vaak's memory … of 16 GB": 16 GB is the PC's total memory.
      - Readings glide on the spring; they never jump (see Motion). After a load or unload the daemon reads the card
        every second for 10 s, because a model fills graphics memory over seconds.
      - Elsewhere: Linux with NVIDIA can split the card per program through `nvidia-smi --query-compute-apps`;
        on a Mac the models use the shared memory, so the Memory meter covers them. Neither is wired yet.
      - The RAM's make or type is not shown: Windows only gives it through WMI, Linux through root-only tools, and
        macOS through system_profiler, so there is no safe way that works everywhere.
    - While paused, "Wake now" sits on the memory row.
    - vaak: "Stop vaak".
  - **No strip, no Privacy row, no Pause.** The strip only repeated the rows. Privacy is one click away in the sidebar,
    and Groq is amber wherever it's chosen. Pause looked the same as Stop; the idle timer (Models → Sleep when idle)
    pauses, and Wake now wakes.
  - **Recent dictations:** the last three, with "All history · N kept" on the group's label line, never as a row
    of its own.
- **Direction:** Tally. Headline is dropped; its code (`data-direction=headline`, `HeadlineBody`, Hind) is still in
  the mock-up and is removed at the next clean-up. Build only Tally from now on.
- **Window size:** the window must fit a 1080p screen at 150% scaling, which leaves about 1280×672. Every state was
  checked at 900×620. The planned 1000×680 default is too tall; size the Tauri window to fit.

## 3. Colour: ink, plus three reserved hues

- **The accent is ink** (`--gesso-accent` = ink). Primary buttons, selected segments and the progress bar are ink.
- **Each hue has one meaning:**

  | Hue | Token | Means only |
  |---|---|---|
  | Red | `--vaak-live` | live: the pill's lamp while listening; the wordmark's dot is that same tally lamp |
  | Green | `--vaak-level` | the microphone level, a check that passed, and the pill's "done" check |
  | Amber | `--vaak-cloud` | something leaves this PC (any cloud provider; Groq was the first). Every cloud choice, route step and badge uses it. Nothing else does. |

- **Warnings and problems are ink**, with a TriangleAlert icon and a heavier title, never red or amber. Red already
  means live and amber means cloud. History's outcome dots follow this: green for pasted, a hollow grey ring for left
  on the clipboard, and a solid ink dot for a dictation that failed.
- **Destructive actions** ask once, through `Confirm` (`src/components/confirm.tsx`), and the dialog's confirm button
  is ink. Gesso's `danger` red is never used. That covers Clear history and Reset settings (outline buttons), deleting
  one dictation, removing a dictionary word, deleting a custom mode, and removing an app or terminal-command rule
  (decision at the time of build, 2026-12-09). Removing one mishearing doesn't ask: it is one small item, quick to add back.
- **No other colour enters.** Greys come from Gesso's text tiers and lines.

## 4. Type and words

- **Fonts:** Inter for everything, in sentence case. The one exception is the wordmark (below).
- **The mark and the wordmark** (decision at the time of build, 2026-12-08):
  - **App icon: व.** It is the Devanagari letter va from Anek Devanagari (Ek Type, OFL), followed by the bindu, a
    graphite tile with a paper letter. In one strand of Indian thought on speech (*vāk*), speech begins as a bindu,
    a point; vaak's tally lamp can be that point. The dot stays red and means "live". Sizes up to 32 px use a small
    master, with a bigger glyph and dot, so it still reads at 16 px. Files come from
    the brand export script (no longer in this repository; `docs/brand/` holds its output): `icon.ico` and `icon.png` here, the web favicon, and Rune's `tray-32.rgba`.
  - **Tray:** the same tile, and its dot follows vaak's state (decision at the time of build, 2026-12-08), mirroring the pill's
    lamp: green when ready, grey while warming or writing, red while listening, ink (light, on the dark tile) for a
    warning, and a hollow grey ring while dictation is paused. Rune paints the dot in code (`TrayLamp` in
    `crates/vaak-hud-rune`), and the icon is replaced only when the lamp changes. *Provisional:* keeping the dark
    badge behind the व rather than a bare glyph that follows the taskbar theme.
  - **Wordmark: "vaak."** It is Anek Latin 600, tracking −12, shipped as outlines (`src/components/wordmark.tsx`),
    so the app never loads the face. The dot comes after the name, matching व., and it is the tally lamp
    (`--vaak-live`). The Devanagari वाक् is never set under or beside it (decision at the time of build, 2026-12-08): the व in the
    icon already carries the script, and वाक् beside "vaak" was the dropped Headline direction.
- **Icons are Phosphor** (`@phosphor-icons/react`, MIT), chosen over Lucide at the time of build. Import them only from `src/components/icons.ts`, which keeps the
  names the code used under Lucide (`Mic`, `TriangleAlert`) and maps each to a Phosphor glyph. Icons are regular
  by default (`IconContext` in `main.tsx`, 24 px, `aria-hidden`). Use `weight="bold"` at 14 px and below, and on
  the pill's glyphs, because Phosphor's regular stroke falls under a pixel there. Use `weight="fill"` for a solid
  glyph (the play chip). Never pass `strokeWidth` or `fill`; Phosphor ignores them.
- **IBM Plex Mono** is only for times, paths, key text, the pill's badges and the mode chips. Those chips are the one
  place with capitals.
- **Words:** plain, modern labels, so "graphics memory", not VRAM, and "your Groq key", not BYOK. Every problem says
  what happened and offers the one thing that fixes it.
- **Claims must be true of the code.** Before writing what vaak does, read the crate that does it. These claims were
  verified against the code:
  - Corrections ignore capitals, match whole words, and run before clean-up (`crates/vaak-core/src/tier0.rs`).
  - Short dictations skip clean-up unless you correct yourself mid-sentence (same file).
  - After pasting, vaak restores copied text, but a copied image or file is lost
    (`crates/vaak-win32/src/clipboard.rs`).
  - Dictations are kept out of Win+V history and cloud clipboard sync (same file).
  - The hotkeys are fixed: hold Right Alt to dictate, hold either Shift as Right Alt goes down for structured, hold Ctrl as it
    goes down for a voice command, and Esc cancels while listening. Only the double-tap window comes from settings (`crates/vaak-win32/src/hotkey.rs`, `crates/vaak-linux/src/hotkey.rs`).
- **Numbers are measured or absent.** Where nothing has been measured, write "Not measured yet". Model sizes come
  from Hugging Face. Never estimate a speed.
- **Process notes stay out of the product.** Internal review and decision notes belong in this document, never in the
  UI.

## 5. Rows and groups

- **Groups have no cards:** a sentence-case label over rows separated by hairlines.
- **Row anatomy:** an 18 px icon, a title, and one grey line of detail on the left; the control or a summary value on
  the right.
  - A row that opens a page ends in a right chevron.
  - **Sub-pages** (decision at the time of build, 2026-12-09) keep a long page to one window: the page becomes an overview of rows
    that open sub-pages (`#/page/sub`). A sub-page's title reads "Modes / Apps and terminals"; the parent is the way
    back and sits on the title's line, so the title still hangs from the headline rule. The sidebar never lists
    sub-pages, and every route change starts at the top of the page.
- **Long lists** (decision at the time of build, 2026-12-09): a list whose order stays put (the Dictionary, A–Z) shows 25 rows a
  page with a pager under it ("26–50 of 149", previous, next, page numbers). A newest-first log (History) shows the
  newest 25 and "Show 25 more" below, because each new entry would shift every page. A filter always searches the
  whole list and goes back to the first page. Words added while the Dictionary is open stay at the top of page 1 until
  you leave it, so a new word never vanishes into its A–Z page.
  - A row that expands in place ends in a down chevron that turns when the row opens (decision at the time of build):
    rows that open need a visible sign that they do.
- **One width per group.** The group's top and bottom lines, the dividers between rows, and every hover, open or
  selected tint share one width.
  - The rows run 12 px past the text column on each side, and each row pads its content back in by 12 px. Text still
    lines up with the page title and the group label.
  - Anything new inside `.rows` follows the same rule (`src/index.css`, "One width for a group").
  - Watch closely for mismatched widths on both dividers and hover/open tints.
  - **A row inside an expandable row** (`.drow`) adds no side padding, because the `.drow` already pads 12 px. Its
    icon, text and control then line up with every plain row. Before 2026-12-09 these rows sat 12 px inside on each
    side (seen on Models' "Clean-up tuning", `.rows > .drow .row` in `src/index.css`).
  - Unlayered rules in `src/index.css` beat Tailwind utilities, so `py-3` or `pl-8` on a `.drow` or `.drow-body` does
    nothing. Put the spacing on an inner element, or give it a class.
- **Strips** (`.pipeline-strip`: Models' "Active stack", Modes' "How vaak picks a mode") always carry a group note
  saying what they show and how to read them, so neither strip is opaque without context.
  - A status dot goes on every step that can be ready or not, and only on those: green when ready, a hollow ring
    when not yet, amber when the step is Groq. A lone dot on one step read as a different kind of step.
  - Arrows join steps that happen in order. Something the steps share, such as graphics memory, sits after a divider.
  - The strip is centred in its row. Keys in a note are key chips, and a mode named in a note is a mode badge, the
    wand glyph and the name in capitals, as the pill shows it.
- **A filter bar inside a group** is a row of its own, with the same 10 px above and below the field.
- **Open or selected = a full-width tint.** Never an inset rounded highlight, and never a card inside a card.
- **Expandable rows** open in place through `<Collapse>` (`src/components/collapse.tsx`). Long text is clamped, with
  "Show all N words".
- **Cards in one row or grid** share one width and height.
- **Approved panel/tile exceptions** (decision at the time of build, 2026-12-13):
  - **About → Software update (`.update-panel`):** a bordered update status panel inside the Software update group holds multi-step download progress, release summary, and the primary Download / Install action so release notes and progress stay visually grouped.
  - **Help & guide** answers what the manual answers, in fewer words; when a feature gains a section in `docs/HELP.md` it gains a question here (the command list, checking a pack, and the meetings commands were added 2026-12-26).
  - **Help & guide (`.ref-tile` grid):** a two-column grid of equal-height quick-reference tiles for core shortcuts and triggers, sharing one width and height across the grid.

## 6. Controls

- **Use Gesso's vendored components** (`src/components/ui/`); never use native selects.
  - Every Select gets `items`, so the field shows the label and not the value. `Choice` (`src/components/choice.tsx`)
    wraps this for short lists.
  - Re-vendor with `pnpm vendor:gesso`. After that, diff `src/components/ui`, because local changes are overwritten.
    Local changes to keep: `select.tsx` gives the list's scroll root the popup's height (`h-full`). Without it, a
    list longer than its popup never scrolled: each wheel turn grew the popup instead, up to the window's height.
  - A two-line Select item (name over detail) grows past the 32 px row (`h-auto py-1.5`, lines `gap-px leading-tight`),
    in `Choice` and in Input's microphone list.
- **A dropdown opens over its own field, 6 px past it on every side**, so it reads as the field opening up without a
  sliver of field showing behind the list (decision at the time of build). This is done with CSS on `[data-side=none]`, and it holds for
  any Select. Next to the window's top or bottom edge, Base UI falls back to opening above or below the field.
- **Which control:**

  | Choice | Control |
  |---|---|
  | On/off | Switch |
  | One of several, where each option needs a sentence | A radio row: the whole row picks it, and an option that's unavailable explains why in its own row |
  | Two or three short options | Segmented |
  | Longer lists | Choice |

- **Hotkeys are flat key chips, never keycaps.** They are shown read-only, with one plain note that changing them isn't
  supported yet (decision at the time of build, 2026-12-08). vaak's keyboard hook has the keys fixed and reads only the double-tap
  window from `config.toml`, so a rebind control would save keys vaak never uses. The chips show `HOTKEYS`
  (`src/data/bridge.ts`), never the config file's hotkey entries. When vaak reads bindings, rebinding comes back as
  recording in place, from vaak's keyboard hook, so Right Alt on its own works.
- **Edits happen in place and save immediately.** There is no Save button, with one exception: the Groq key is tried
  against Groq before it is stored.
  - Adding a rule turns the list's last row into the form.
  - A dialog appears only to confirm something destructive.
  - Changing a setting never sends the user back through setup.
- **Themes:** Auto, Light and Dark, remembered, with Auto following Windows live. Both themes must hold up; check
  every new surface in dark. **Keep the existing sidebar layout and theme-switcher controls unchanged** (decision at the
  time of build, 2026-12-05).
- **Loading states & page transitions:** Never flash a blank page (`return null`) while `useLoad` fetches from the
  bridge. Show row-matched loading skeletons (`--gesso-raised`) and a subtle, short page-enter transition (respecting
  `prefers-reduced-motion`).
- **Modes page (shipped):** An overview that fits one window: the precedence strip, a **Set up** group of four rows
  that open sub-pages (Your modes, Apps and terminals, Inside terminal panes, Voice actions; each shows its count), and
  the fallback mode. **Your modes** makes each mode understandable at a glance (plain-English purpose + concrete
  *"What you say → What vaak writes"* example) and creates or edits custom modes alongside built-ins; **Voice actions**
  holds the plugin toggles. Each action shows how it is said: what the user supplies is in angle
  brackets, never in the pack's own syntax (`go to line <number>`, `scroll <up|down>`, and `<text>` for a free
  payload). Chosen from four layouts in a prototype that is no longer in the repository.
- **Voice actions, for someone writing a pack** (owner chose "in place" over "gathered at the top" from a prototype,
  2026-12-24):
  - **vaak says how an action is said**, not the page: the first way that runs, then the others after "also:". A way
    of saying it that is left out is never offered as the way to say it.
  - **The page is there whenever the folder has a file**, even if none of them is a pack: the reasons are the
    point.
  - **A mistake shows where it is.** The pack's row carries a count ("2 mistakes"); opened, the reason sits under the
    action it is about, with the file's name at the foot. An action that cannot run at all has no way to say it and
    is tagged "Does not run". A file that is not a pack is a row of its own, tagged "Not a pack yet", with the
    parser's reason. The Modes overview row adds the count after "N of M on".
  - **Mistakes are ink** with the TriangleAlert icon, like every other problem (§3). The prototype drew them in
    amber; amber means cloud, so the page does not.
  - **Try a command** comes first on the page: a field for the words, the app in front, whether the cursor is in
    a text field, and whether the app is a terminal (asked apart from the app, since a pack may be made for a
    terminal). The words pass through Tier 0 clean-up (filler words removed, dictionary corrections applied) before
    matching, as in dictation; when that changes what was typed, the matched words appear above the two columns
    inside the same fixed-height box. An answer to what was asked a moment ago is dimmed until the new one arrives, so a green check never
    stands beside words it was not given for. The app is chosen, never detected, because Settings is the window in front while you try. The
    answer has one column for each key, and a fixed height so the packs below do not move. A command that would run
    shows a green check (a check that passed, §3) and its steps in order; otherwise "Runs nothing" and why.
  - **Steps scroll inside the answer** when a command has more than fit, so the last step is never cut off unseen.
  - **Open file** is at the foot of an opened pack, beside the file's name, and on the row of a file that is not a
    pack. It opens that one file in the app this PC uses for `.toml`; **Open folder** on the group opens the folder.
  - **Pack mistakes are an issue like any other** (§8): Home's "Needs a look" has a row naming the files, with
    "Show" leading here, and the sidebar says "Needs a look". It does not block dictation.
  - **Settings reads the packs itself, from disk**, when its window comes to the front and every 3 s while in view.
    A file saved in an editor shows here without a click, and the mistakes are known while vaak is not running.
- **Dictionary page (shipped — unified single list):** Merges terms, 1–3 spoken voice calibration samples (smart VAD
  auto-stop), and auto-learned or manual mishearings into a single expandable **Your words** list (one row per word,
  A–Z, in pages; see Long lists; the options were in a prototype that is no longer in the repository), with a top **Add / Add & teach** bar and live **Test sentence** before/after verification (`Whisper heard → vaak wrote ✓`).

## 7. Motion

- **One spring:** `--spring` is critically damped, as a CSS `linear()` curve, so it settles without overshoot. Layout
  moves never overshoot.
- **Budgets (300 ms or less):** the one exception is the memory meters. They show readings that arrive a second
  apart while models load, so they move on a spring rather than jumping (decision at the time of build, 2026-12-09); at 300 ms each
  reading would be a separate step.

  | Motion | Duration |
  |---|---|
  | Pill width | 240 ms |
  | Segmented pill | 240 ms (Motion, bounce 0) |
  | Chevron | 240 ms |
  | Accordion open | 260 ms; contents fade in and settle 4 px |
  | Accordion close | 220 ms |
  | Pill appear | 180 ms, fade + scale 0.96 → 1 |
  | Memory meters (bars and figures) | 800 ms visual (Motion spring, bounce 0); still by about 1.1 s |

- **Reduced motion:** under `prefers-reduced-motion`, rows and chevrons switch without animating.
- **Verify motion frame by frame,** not from stills. Sample the value every animation frame in one headless page and
  check three things: it reaches its final value within budget, it never goes past it, and it never reverses. This
  is how the accordion was checked: open settled at 261 ms and close at 220 ms, with no overshoot.

## 8. Unhappy states

- **One source:** `issuesOf(status, packs)` (`src/lib/issues.ts`) feeds Home's "Needs a look" and "Needs a decision", the
  sidebar status line, and the warning the pill shows. (Input's microphone line reads the status directly.) Diagnostics reads the same status.
  A problem never appears in one place and goes missing in another.
- **Each issue has two flags:**
  - `blocking`: whether you can still dictate. It changes Home's headline and makes the pill show the reason when you
    try.
  - `kind`: problem or decision. No NVIDIA graphics card is a decision, not an error.
- **The sidebar never says "Ready" while something is wrong, or while the models load.**
- **Models loading** (speech state `loading`: vaak starting up, or waking its models for a dictation or Wake now):
  Home's headline says "Loading models", the stage pill shows the sweep, and the sidebar says it with the warming
  lamp. The daemon's IPC server answers a status request itself when the daemon is busy for more than 600 ms (the last
  status, marked `loading` while models load), so the window never keeps showing "Ready" while the real pill says
  otherwise, and never decides vaak isn't running because it was busy.
- **vaak not running:** settings still open and save. Home says it once, with a Start button; every other page shows
  a band. The hotkey chips are dimmed, with the reason given.
- **Empty states** use the real pill as their picture, never a hand-drawn illustration. "No history yet" and
  "history is off" are different states.
- **Scenarios** (`?s=`): `ok`, `first-run`, `downloading`, `no-gpu`, `speech-stopped`, `mic-missing`, `vaak-off`,
  `history-off`, `long`, `wsl-off`, `full` (History at its cap of 50, a 149-word Dictionary), `models-loading`, `sleeping`, `pack-problems` (a pack with a way of saying a command left out and a command that cannot run, and a file that is not a pack). A new state gets a scenario, and every page has to read right in it.

## 9. The pill

The real pill is drawn by Rune in the vaak process. The settings window only previews it, so the preview must stay
something Rune can draw.

- **Tally Ceramic (Dark & Light):** The pill ships in Tally Ceramic with independent **Dark** and **Light** themes
  (`hud.theme`, chosen on Appearance separately from the window theme so users can mix a light window with a dark pill
  or vice versa). Both themes share the same capsule geometry, crisp 1.5 px border (no outer halo), sunken meter
  trough, and ceramic badge wells.
- **Rune's limits:** animate only what Rune's live bindings can change (opacity, offset, scale, fill, size, text
  colour, border, shadow, width fraction). Put flair on the page around the pill, not on the pill.
- **Anatomy, left to right:**
  1. the lamp: grey while warming, red while live, a green check when done, a triangle for a warning;
  2. the level meter while listening; while warming ("Loading models") and writing, the same track with an 18 px
     segment that eases across and back, 0.9 s each way (decision at the time of build, 2026-12-09: a grey dot and "Getting
     ready" alone didn't communicate that vaak was busy). Rune drives it from the ballistics thread (`SWEEP_*`);
  3. the state in words;
  4. the app badge, with a 12 px window glyph;
  5. the mode badge, with a 12 px wand glyph.

  The glyphs distinguish the app badge from the mode badge at a glance. Rune must
  draw the same two glyphs (Phosphor `app-window` and `magic-wand`, bold); whether it can draw an icon path is
  unchecked.
- **The level meter** is one bar:
  - it rises in 12 ms and falls over 300 ms;
  - a 3 px peak segment holds for 0.7 s, then falls at 0.8 per second;
  - the peak turns white in the top seventh.

  Chosen at the time of build for a distinct broadcast-meter look rather than vertical equalizer bars. The Rune pill uses the same numbers
  (`src/components/meters.tsx`).
- **The command list ("what can I say")** is a box 10 px from the pill, on the side away from the screen edge. It
  appears when the command key is held for 0.6 s with nothing said. The owner chose it from three prototypes on
  2026-12-23 (a full panel, this short list, and a strip on the pill).
  - **The short list** is as wide as the widest pill (386 px) and always six rows tall, so it never changes size
    as the app in front changes. Each row is what to say and, at the right, what it does. Values the speaker
    supplies are grey and in angle brackets: `go to line <number>`, `open file <text>`. The last line names one
    command that works in every app and offers the word that shows the rest: `say more for 18 others`. That
    example is shown whole, values included (`google <text>`), so saying it as shown runs it; it is the first
    such command of 16 characters or fewer, and there is none if all are longer. A number with a range says the
    range: `tab <number 1-8>`.
  - **The full list**, after "more", is two columns of 13 lines, 560 px wide: the app's commands, then
    "Anywhere". It does not scroll, because the pill's window takes no input; a list too long for it ends in
    "and N more, listed in Settings".
  - **Order:** in "Anywhere", the launcher (web searches, media, snippets) leads, then meetings, and selection
    editing comes last, because it only does something with text selected (owner's decision, 2026-12-24). So the
    example on the short list's last line is never a command that needs a selection. A pack may set `order`.
  - **Every row is a command that runs.** The list comes from the matcher's own pass, so a command that is
    switched off, broken, or blocked while a text field is focused is not shown. A full list left up from "more"
    is drawn again at the next hold if the window in front can be told something else.
  - **Whether a release was silent is decided from the recording**, as for any hold, never from the level that
    opens the list. A quiet command said with the list up still runs.
  - **Type:** what to say is key text, so IBM Plex Mono; descriptions and the last line are Inter. Colours are
    the pill's own, in both themes.
  - **It is a window of its own** (`list_view` in `crates/vaak-hud-rune`), so nothing about the pill changes when
    it shows. It appears and goes at once; only its window fades where the platform can.
  - **Not built:** the row for the command being said does not light up (the words are only known after the key
    is let go), and the full list needs the key let go after "more" for the same reason.

## 10. Checking work

- **The laptop is fragile** (WSL2, 7.6 GB). Use one headless browser at a time, briefly; never run a batch of
  screenshots, and never run a browser during a build.
- **Review sheets put many states in one screenshot:**
  - `?view=states` shows unhappy states as whole windows at half size. `&fw=&fh=` sets the window size.
  - `?view=pages` shows every page at full length.
  - `?view=meter` and `?view=pill` show the meter and pill sheets.
- **Popups render outside the zoomed frames,** so check an open Select or dialog in a real window.
- **The Explain popup's edge is drawn by Windows 11** (DWM border colour set to the border token), so it is one
  weight along the rounded corners; a CSS border was cut at the corners and looked faded (decision at the time of build, 2026-12-09). Where
  Windows can't, the page keeps its CSS border.
- **Pages scroll up and down only.** The page viewport hides sideways overflow, and the window never overscrolls,
  so a sideways swipe on a touchpad doesn't slide the page or go back a page (decision at the time of build, 2026-12-09).
- **Hands-free timing reads "Within 300 ms"**, with the row saying "tap … twice, quickly": a bare "300 ms" didn't say
  what it timed (decision at the time of build, 2026-12-09).
- **Measure alignment instead of eyeballing it:** element edges, line widths, and the text start against the page
  title.
- **Designed but not built** in the vaak process yet: listed in `README.md`. Each item requires an explicit product
  decision before being built.
