/* vaak · "What makes vaak different": Index + one stage (decision at the time of build). Shared by C and F.

   Markup (the page owns the section and its h2; this fills the host):
     <link rel="stylesheet" href="./shared/features.css">
     <div data-features data-dark data-device="laptop"></div>
         data-dark            dark apps + dark pill (omit on light pages)
         data-device="laptop" the demo plays on a Windows 11 desktop inside a laptop drawn in CSS (bezel + camera,
                              glass, space-grey deck, floor shadow). The desktop is a fixed design size (820×512,
                              or 400×300 when the stage is under 560px wide) scaled to the column, so its inside
                              never reflows. Without it: the app windows alone, with the pill floating over them.
         data-tour="off"      no auto tour (also off under prefers-reduced-motion, which shows static end states)
     <script src="./shared/icons.js"></script>      the app's Phosphor glyphs (required: every icon here is a #ph-* use)
     <script src="./shared/pill.js"></script>
     <script src="./shared/features.js"></script>   after icons.js and pill.js; auto-mounts every [data-features]
   Or mount by hand: window.VaakFeatures.mount(el, { dark: true, tour: false, device: "laptop" }).

   What it builds: LEFT, the index only: 8 tabs (Phosphor glyph + name, hairline rows) that stretch so the list's
   top meets the header's top and its bottom meets the bottom of the stage (the laptop deck, or the window).
   RIGHT: the active feature's header (h3 + description, all 8 stacked in one fixed cell, round pause/play button
   at its right end), then the "You say" line, then the stage. Every scene is a real Windows 11 app built in
   HTML/CSS (Notepad, Chrome, Windows Terminal, vaak Settings) with Windows caption buttons; no drawn windows.
   Each feature plays like vaak: the pill goes listening → writing → pasted, and output (.vf-out) only appears at
   "pasted". The caret only shows while a field is empty. Hover / focus / click / ↑↓ / Home / End switch features;
   the tour advances only while on screen and stops once the visitor takes over (Play resumes it).
   Class names are prefixed vf-; ids are prefixed per instance (vf1-, vf2-…). Boxes whose content changes carry
   data-fixed (checked by shared/fixed-check.js with ?qa).

   Theming: set any of these on :root, an ancestor or the host: --vf-ink-1/2/3, --vf-line, --vf-line-2,
   --vf-surface, --vf-control, --vf-accent (caret, prompt, taskbar accent), --vf-sel, --vf-shadow, --vf-font,
   --vf-font-display, --vf-mono, --vf-radius, --vf-radius-lg, --vf-stage-h (plain mode window height),
   --vf-head-h, --vf-wall (laptop wallpaper), (rarely) --vf-cloud / --vf-ok. See shared/features.css.

   Also exposed: VaakFeatures.data (the 8 features: name, desc, steps, body, and act/say/lands for a
   call-and-response layout), VaakFeatures.makeStage(host, id, { only, dark, device }), VaakFeatures.pillOpts(step).
   Copy text: COPY.md R3.3; demo outputs are illustrative. */
(function () {
  "use strict";
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const sleep = (ms) => new Promise((r) => setTimeout(r, reduced ? 0 : ms));
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
  // assets/ folder resolved relative to this script's URL (works at root or any subpath)
  const SCRIPT_DIR = ((document.currentScript && document.currentScript.src) || "").replace(/[^/]*$/, "");
  const MARK_SRC = SCRIPT_DIR ? new URL("../assets/vaak-mark.svg", SCRIPT_DIR).href : "./assets/vaak-mark.svg";

  /* Icons: the Settings app's own library (Phosphor 2.1.10 via shared/icons.js, which injects #ph-* symbols).
     Regular weight above 14px, "-bold" at 14px and under: the app's rule. Windows caption buttons use the regular
     (hairline) glyphs on purpose, as Windows draws them. */
  const ph = (name, cls = "") => `<svg class="ph${cls ? " " + cls : ""}" aria-hidden="true"><use href="#ph-${name}"/></svg>`;
  const FI = ["quotes", "note-pencil", "chat-centered-text", "crosshair", "terminal-window", "play-circle", "book-open-text", "shield-check"];
  const ico = (k) => ph(FI[k] || FI[0], "vf-ico");
  const copyBtn = (text) => `<button class="vf-copy" type="button" data-copy-text="${esc(text)}" data-fixed="vf-copy"><span class="vf-c1">${ph("copy-bold")}Copy</span><span class="vf-c2">${ph("check-bold")}Copied</span></button>`;
  const OK = `<span class="vf-ok">${ph("check-bold")}</span>`;
  const RA = '<span class="vf-k">Right Alt</span>';
  const MARK = `<img class="vf-vmark" src="${MARK_SRC}" alt="" width="16" height="16">`;
  const SHELL_CMD = "du -ah . | sort -rh | head -5";
  const PS_CMD = "Get-ChildItem -Filter *.log";
  const EXPLAIN = "Running it twice has the same effect as running it once.";

  /* ── Windows 11 app chrome, in HTML/CSS ─────────────────────────────────────────────────────────────── */
  const CAPS = `<span class="vf-caps" aria-hidden="true"><i>${ph("minus")}</i><i>${ph("square")}</i><i class="vf-cx">${ph("x")}</i></span>`;
  // a tab; t = the contexts (space-separated) in which it is the selected tab, for multi-step scenes
  const tab = (icon, label, { t = "" } = {}) =>
    `<span class="vf-wtab${t ? "" : " vf-on"}"${t ? ` data-t="${t}"` : ""}>${icon}<span class="vf-wtab-l">${esc(label)}</span><span class="vf-wtab-x">${ph("x-bold")}</span></span>`;
  const strip = (tabsHtml, extra = "") =>
    `<div class="vf-tb" aria-hidden="true">${tabsHtml}<span class="vf-newtab vf-plus">${ph("x-bold")}</span>${extra}<span class="vf-drag"></span>${CAPS}</div>`;

  const notepad = ({ file, doc, ln = "Ln 1, Col 1", pos = "", attrs = "" }) => `<div class="vf-app vf-np ${pos}"${attrs}>
      ${strip(tab(ph("note-pencil-bold"), file))}
      <div class="vf-menu" aria-hidden="true"><span>File</span><span>Edit</span><span>View</span><span class="vf-menu-end">${ph("gear")}</span></div>
      <div class="vf-main vf-doc">${doc}</div>
      <div class="vf-status" aria-hidden="true"><span>${ln}</span><span class="vf-sp"></span><span>100%</span><span>Windows (CRLF)</span><span>UTF-8</span></div></div>`;

  const chrome = ({ fav, title, url, page, pos = "", attrs = "" }) => `<div class="vf-app vf-cr ${pos}"${attrs}>
      ${strip(tab(ph(fav + "-bold"), title))}
      <div class="vf-crbar" aria-hidden="true"><span class="vf-nav">${ph("arrow-left")}${ph("arrow-right")}${ph("arrow-clockwise")}</span>
        <span class="vf-omni">${ph("lock-simple-bold")}<span class="vf-url">${url}</span>${ph("star")}</span><span class="vf-nav">${ph("dots-three-vertical-bold")}</span></div>
      <div class="vf-main vf-page">${page}</div></div>`;

  const terminal = ({ tabsHtml, body, pos = "", attrs = "" }) => `<div class="vf-app vf-wt ${pos}"${attrs}>
      ${strip(tabsHtml, `<span class="vf-newtab vf-dd">${ph("caret-down-bold")}</span>`)}
      <div class="vf-main vf-con">${body}</div></div>`;

  // File Explorer (Windows 11): tab strip, command bar with breadcrumb + search, a file list. Nothing in it is editable.
  const EX_FILES = [["folder-simple", "Receipts", "Folder"], ["file-text", "standup-notes.txt", "Text Document"],
    ["package", "vaak-setup.exe", "Application"], ["file-text", "invoice-november.pdf", "PDF"]];
  const explorer = ({ pos = "", attrs = "" } = {}) => `<div class="vf-app vf-ex ${pos}"${attrs}>
      ${strip(tab(ph("folder-simple-bold"), "Downloads"))}
      <div class="vf-exbar" aria-hidden="true"><span class="vf-nav">${ph("arrow-left")}${ph("arrow-right")}</span>
        <span class="vf-crumb">${ph("desktop")}This PC<span class="vf-sep">›</span>Downloads</span>
        <span class="vf-exsearch">${ph("magnifying-glass")}Search Downloads</span></div>
      <div class="vf-main vf-exlist" aria-hidden="true">${EX_FILES.map(([i, n, t]) =>
        `<div class="vf-exrow">${ph(i)}<span>${esc(n)}</span><span class="vf-dim">${t}</span></div>`).join("")}</div></div>`;
  const SEARCH_Q = "best filter coffee near Koramangala";

  const NAV = [["house", "Home"], ["clock-counter-clockwise", "History"], ["magic-wand", "Modes"], ["book-open-text", "Dictionary"],
    ["keyboard", "Input"], ["cpu", "Models"], ["shield-check", "Privacy & cloud"]];
  const settings = ({ page, body, pos = "", attrs = "" }) => `<div class="vf-app vf-vs ${pos}"${attrs}>
      <div class="vf-tb vf-tb-plain" aria-hidden="true"><span class="vf-tb-title">${MARK}vaak Settings</span><span class="vf-drag"></span>${CAPS}</div>
      <div class="vf-main vf-vs-main"><div class="vf-vs-nav" aria-hidden="true">${NAV.map(([i, l]) =>
        `<span${l === page ? ' class="vf-on"' : ""}>${ph(i)}<span>${esc(l)}</span></span>`).join("")}</div>
        <div class="vf-vs-body"><h5 class="vf-vs-h">${esc(page)}</h5>${body}</div></div></div>`;

  const U = (path) => `<span class="vf-u">dev@wsl</span>:<span class="vf-p">${path}</span>$`;

  /* ── The eight features. Each has one or more steps; a step is one dictation: pill options, what the speaker
        says, and how the pill reports it. c = which window/pane the step happens in (multi-step scenes). ── */
  const F = [
    { name: "Faithful by default",
      desc: "Pure speech-to-text plus your Dictionary. Fillers gone, your words kept. No AI rewriting unless you ask.",
      steps: [{ pill: { app: "Notepad", mode: "PROSE" }, said: '<span class="vf-filler">um,</span> so, the build is green', words: 5 }],
      body: notepad({ file: "standup.txt", ln: "Ln 2, Col 24", attrs: ' data-fixed="vf-f1"',
        doc: `<div>Standup, Tuesday</div><div class="vf-line"><span class="vf-caret vf-empty"></span><span class="vf-out">So, the build is green.</span></div>` }),
      act: `Hold ${RA} and talk`, say: "um, so, the build is green",
      lands: `<span class="vf-out">So, the build is green.</span>` },

    { name: "Edit by voice", ai: true,
      desc: "Select text, hold Right Alt, say “make this concise”, “fix grammar” or “translate this to Hindi”.",
      steps: [{ pill: { app: "Gmail", mode: "PROSE" }, said: "make this concise", words: 8 }],
      body: chrome({ fav: "envelope-simple", title: "Draft to the team", url: "<b>mail.google.com</b>/mail/u/0/#drafts", attrs: ' data-fixed="vf-f2"',
        page: `<div class="vf-mail"><div class="vf-mail-h">New message</div>
          <div class="vf-mrow"><span>To</span>Launch crew</div><div class="vf-mrow"><span>Subject</span>Launch date</div>
          <div class="vf-mbody"><p>Hi all,</p><div class="vf-swap"><p class="vf-before"><mark class="vf-mark">I wanted to let everyone know that we are going to need to push the launch to Friday because the installer isn’t finished yet.</mark></p>
          <p class="vf-after">Launch moves to Friday: the installer isn’t finished.</p></div></div></div>` }),
      act: `Select a sentence, hold ${RA}`, say: "make this concise",
      lands: `<span class="vf-out">Launch moves to Friday: the installer isn’t finished.</span>` },

    { name: "Explain anything", ai: true,
      desc: "Select it and say “explain this”. The answer opens in a small popup with Copy.",
      steps: [{ pill: { app: "Chrome", mode: "" }, said: "explain this", label: "Explained" }],
      body: chrome({ fav: "file-text", title: "API retries", url: "<b>wiki.local</b>/api/retries", attrs: ' data-fixed="vf-f3"',
        page: `<article class="vf-art"><h5>Retries</h5><p>Retries are safe here because the operation is <mark class="vf-mark">idempotent</mark>.</p>
          <p class="vf-dim">Back off 200 ms, doubling, up to five tries.</p></article>
          <div class="vf-pop vf-out" role="note"><header><span class="vf-inline">${MARK}Explain</span>${copyBtn(EXPLAIN)}</header><p>${EXPLAIN}</p></div>` }),
      act: `Select a word, hold ${RA}`, say: "explain this",
      lands: `<div class="vf-pop vf-small vf-out"><header><span>Explain</span>${copyBtn(EXPLAIN)}</header><p>${EXPLAIN}</p></div>` },

    { name: "It knows where you are",
      desc: "PROSE in Chrome, AGENT in claude, SHELL in PowerShell. The mode picks itself from the app or terminal pane you’re in.",
      steps: [
        { c: 0, pill: { app: "Chrome", mode: "PROSE" }, said: "thanks, I’ll send it tonight", words: 5 },
        { c: 1, pill: { app: "claude", mode: "AGENT" }, said: "refactor the auth middleware to use the token cache", words: 9 },
        { c: 2, pill: { app: "PowerShell", mode: "SHELL" }, said: "list the log files in this folder", words: 4 },
      ],
      body: `<div class="vf-multi vf-m4" data-fixed="vf-f4">
        ${chrome({ fav: "envelope-simple", title: "Re: the invoice", url: "<b>mail.google.com</b>/mail/u/0/#inbox", pos: "vf-pos-a", attrs: ' data-front="0"',
          page: `<div class="vf-mail"><div class="vf-mail-h">Reply</div><div class="vf-mbody"><div class="vf-line"><span class="vf-caret vf-empty" data-o="0"></span><span class="vf-out" data-o="0">Thanks, I’ll send it tonight.</span></div></div></div>` })}
        ${terminal({ pos: "vf-pos-b", attrs: ' data-front="1 2"',
          tabsHtml: tab(ph("linux-logo-bold"), "claude", { t: "0 1" }) + tab(ph("terminal-window-bold"), "PowerShell", { t: "2" }),
          body: `<div class="vf-pane" data-c="0 1"><div class="vf-dim">claude · ~/vaak</div>
              <div class="vf-ccbox"><span class="vf-ps1">&gt;</span> <span class="vf-caret vf-empty" data-o="1"></span><span class="vf-out vf-cmd" data-o="1">Refactor the auth middleware to use the token cache.</span></div>
              <div class="vf-dim vf-hint">? for shortcuts</div></div>
            <div class="vf-pane" data-c="2"><div class="vf-dim">PowerShell 7.4</div><div class="vf-cmdrow"><span><span class="vf-pps">PS C:\\logs&gt;</span> <span class="vf-caret vf-empty" data-o="2"></span><span class="vf-out vf-cmd" data-o="2">${esc(PS_CMD)}</span><span class="vf-caret vf-out" data-o="2"></span></span></div></div>` })}
        </div>`,
      act: `Hold ${RA} in any app or pane`, say: "refactor the auth middleware…",
      lands: `<span class="vf-out">claude → AGENT · Chrome → PROSE · PowerShell → SHELL</span>` },

    { name: "Shell safe", ai: true,
      note: { full: "vaak never runs a shell command. You press Enter.", short: "vaak never runs it. You press Enter." },
      desc: "Say what you want in plain English. The command lands at your prompt, ready for you to read.",
      steps: [{ pill: { app: "bash", mode: "SHELL" }, said: "show the five biggest files here" }],
      body: terminal({ attrs: ' data-fixed="vf-f5"', tabsHtml: tab(ph("linux-logo-bold"), "Ubuntu"),
        body: `<div>${U("~/vaak")} ls</div><div><span class="vf-p">apps  crates  docs  scripts</span>  Cargo.toml</div>
          <div class="vf-cmdrow"><span>${U("~/vaak")} <span class="vf-caret vf-empty"></span><span class="vf-out vf-cmd">${esc(SHELL_CMD)}</span><span class="vf-caret vf-out"></span></span></div>` }),
      act: `Hold ${RA} in a terminal`, say: "show the five biggest files here",
      lands: `<span class="vf-out vf-cmdrow"><span><span class="vf-ps1">$</span> <span class="vf-cmd">${esc(SHELL_CMD)}</span></span></span>` },

    { name: "Voice actions",
      desc: "Say “google” and what you want, with no text box in focus. Chrome opens the search. Read-only actions run straight away.",
      // nothing editable has focus (File Explorer is in front), so the words are an action, not text; at "done"
      // Chrome comes to the front with the search open (st.after = the app that has focus afterwards)
      steps: [{ pill: { app: "Explorer", mode: "" }, said: "google best filter coffee near Koramangala", label: "Searched", after: "Chrome" }],
      body: `<div class="vf-multi vf-m6" data-fixed="vf-f6">
        ${explorer({ pos: "vf-pos-a" })}
        ${chrome({ fav: "magnifying-glass", title: "best filter coffee near Koramangala - Google Search", pos: "vf-pos-b vf-later",
          url: `<b>google.com</b>/search?q=${SEARCH_Q.replace(/ /g, "+")}`,
          page: `<div class="vf-serp">
            <div class="vf-serp-top"><span class="vf-serp-wm">Google</span><span class="vf-serp-q">${ph("magnifying-glass-bold")}<span>${SEARCH_Q}</span></span></div>
            <div class="vf-serp-tabs" aria-hidden="true"><span class="vf-on">All</span><span>Maps</span><span>Images</span><span>News</span></div>
            ${[0, 1, 2].map((i) => `<div class="vf-serp-r" aria-hidden="true"><i class="vf-sk vf-sk-site"></i><i class="vf-sk vf-sk-title vf-sk-w${i}"></i><i class="vf-sk"></i><i class="vf-sk vf-sk-short"></i></div>`).join("")}
          </div>` })}
        </div>`,
      act: `Hold ${RA} with no text box in focus`, say: `google ${SEARCH_Q}`,
      lands: `<span class="vf-out vf-inline">${ph("google-chrome-logo")}Chrome opens the search</span>` },

    { name: "Your words, spelled your way",
      desc: "Teach a name with 1–3 voice samples; check it with Test sentence.",
      steps: [{ pill: { app: "Settings", mode: "" }, said: "meet me in koramangala at four", words: 6, label: "Test sentence" }],
      body: settings({ page: "Dictionary", attrs: ' data-fixed="vf-f7"',
        body: `<div class="vf-dict-row"><strong>Koramangala</strong><span class="vf-samples"><i></i><i></i><i></i>3 voice samples</span></div>
          <div class="vf-vs-label">Test sentence</div>
          <div class="vf-field"><div class="vf-line"><span class="vf-caret vf-empty"></span><span class="vf-out">Meet me in <mark class="vf-mark">Koramangala</mark> at four.</span></div>
          <p class="vf-note vf-out vf-inline">${OK}Heard right</p></div>` }),
      act: `Test sentence, after 3 samples`, say: "meet me in koramangala at four",
      lands: `<span class="vf-out">Meet me in <mark class="vf-mark">Koramangala</mark> at four. ${OK}</span>` },

    { name: "Private by architecture",
      desc: "Everything runs on your PC. If you choose a cloud provider, an amber Cloud badge shows whenever audio or text leaves it.",
      steps: [
        { c: 0, pill: { app: "Notepad", mode: "", cloud: false }, said: "note to self: call the bank", words: 6 },
        { c: 1, pill: { app: "Notepad", mode: "", cloud: true }, said: "remind me to email the landlord", words: 6 },
      ],
      body: `<div class="vf-multi vf-m8" data-fixed="vf-f8">
        ${settings({ page: "Privacy & cloud", pos: "vf-pos-a",
          body: `<div class="vf-routes">
            <div class="vf-route vf-local"><h6><span class="vf-radio"></span>${ph("desktop")}This PC</h6><p>Speech and clean-up run on your machine. Nothing leaves it.</p></div>
            <div class="vf-route vf-cloud"><h6><span class="vf-radio"></span>${ph("cloud")}Cloud provider</h6><p>Optional, with your own key. The pill shows <span class="vf-cloud-badge">${ph("cloud-bold")}Cloud</span> while it’s used.</p></div></div>` })}
        ${notepad({ file: "notes.txt", ln: "Ln 2, Col 32", pos: "vf-pos-b", attrs: ' data-front="0 1"',
          doc: `<div class="vf-line"><span class="vf-caret vf-empty" data-o="0"></span><span class="vf-out" data-o="0">Note to self: call the bank.</span></div>
            <div class="vf-line"><span class="vf-caret vf-empty" data-o="1"></span><span class="vf-out" data-o="1">Remind me to email the landlord.</span></div>` })}
        </div>`,
      act: `Choose a cloud provider (optional)`, say: "note to self: call the bank",
      lands: `<span class="vf-out vf-inline">Note to self: call the bank. <span class="vf-cloud-badge">${ph("cloud-bold")}Cloud</span></span>` },
  ];

  // Every step states all pill options, so a scene never inherits the previous one's Cloud badge or mode.
  const pillOpts = (st) => Object.assign({ mode: "", cloud: false }, st.pill);
  // which taskbar app has focus for a step
  const APP = { Notepad: "notepad", Gmail: "chrome", Chrome: "chrome", Explorer: "explorer", claude: "terminal", PowerShell: "terminal", bash: "terminal", Settings: "vaak" };

  /* ── The Windows 11 desktop around the scenes (laptop only): wallpaper, taskbar, tray ─────────────────── */
  const TASKBAR = `<div class="vf-taskbar" aria-hidden="true">
      <div class="vf-tb-apps"><i class="vf-start">${ph("windows-logo")}</i><i>${ph("magnifying-glass")}</i><i data-a="explorer">${ph("folder-simple")}</i>
        <i data-a="chrome">${ph("google-chrome-logo")}</i><i data-a="terminal">${ph("terminal-window")}</i><i data-a="notepad">${ph("note-pencil")}</i>
        <i data-a="vaak">${MARK}</i></div>
      <div class="vf-tray">${ph("caret-up-bold")}${ph("wifi-high-bold")}${ph("speaker-simple-high-bold")}${ph("battery-high-bold")}<span class="vf-clock">10:42<br>14-12-2026</span></div></div>`;

  /* ── Stage: "You say" line, then the device (laptop or plain) holding every scene stacked in one cell, and
        one pill ──────────────────────────────────────────────────────────────────────────────────────────── */
  function makeStage(host, id, opts = {}) {
    const dark = opts.dark != null ? !!opts.dark : host.hasAttribute("data-dark") || !!host.closest(".vf-dark");
    const laptop = (opts.device || "") === "laptop";
    host.classList.add("vf-root", dark ? "vf-dark" : "vf-light");
    const only = opts.only; // build a single scene (e.g. static inline windows)
    const ks = only == null ? F.map((_, k) => k) : [only];
    const saids = ks.map((k) => F[k].steps.map((st, i) =>
      `<div data-k="${k}" data-s="${i}">${ph("microphone")}<span class="vf-who">You say</span><q>${st.said}</q></div>`).join("")).join("");
    // Notes row, right above the screen: what a feature needs (a language model) and, for SHELL, what vaak never does.
    // One row per feature, all stacked in one fixed-height cell, so the screen never moves.
    const AI_TIP = "Needs a language model: the bundled one on your PC, or a cloud provider with your own key";
    const notes = ks.map((k) => `<div data-k="${k}">${F[k].ai
        ? `<span class="vf-chip" title="${AI_TIP}">${ph("sparkle-bold")}<span class="vf-l-full">Uses AI · on your PC or your key</span><span class="vf-l-short">Uses AI</span><span class="vf-sr">. ${AI_TIP}</span></span>` : ""}${F[k].note
        ? `<span class="vf-note">${ph("shield-check-bold")}<span class="vf-l-full">${esc(F[k].note.full)}</span><span class="vf-l-short">${esc(F[k].note.short)}</span></span>` : ""}</div>`).join("");
    const desk = `<div class="vf-desk" data-app="notepad">
        <div class="vf-scenes">${ks.map((k) => `<div class="vf-scene" data-k="${k}" data-ctx="0">${F[k].body}</div>`).join("")}</div>
        <div class="vf-pill-slot" data-fixed="${id}-pill"><div></div></div>${laptop ? TASKBAR : ""}</div>`;
    host.innerHTML = `<div class="vf-said" data-phase="done" data-fixed="${id}-said">${saids}</div>` +
      `<div class="vf-notes" data-fixed="${id}-notes">${notes}</div>` + (laptop
      ? `<div class="vf-device vf-laptop" data-fixed="${id}"><div class="vf-lid"><div class="vf-screen">${desk}</div></div><div class="vf-deck"></div></div>`
      : `<div class="vf-device" data-fixed="${id}">${desk}</div>`);
    const pill = VaakPill.mount($(".vf-pill-slot > div", host), { app: "Notepad", mode: "PROSE", dark });
    pill.set("idle");
    const saidBox = $(".vf-said", host), deskEl = $(".vf-desk", host), dev = $(".vf-device", host);
    let gen = 0, current = -1;
    const scene = (k) => $(`.vf-scene[data-k="${k}"]`, host);

    // Fit: compact layout under 560px; the laptop's fixed-size desktop is scaled to the screen (never reflowed).
    function fit() {
      const w = dev.clientWidth; if (!w) return;
      dev.classList.toggle("vf-compact", w < 560);
      if (laptop) deskEl.style.setProperty("--vf-k", ($(".vf-screen", host).clientWidth / deskEl.offsetWidth).toFixed(4));
    }
    if ("ResizeObserver" in window) new ResizeObserver(fit).observe(dev);
    fit();

    function say(k, i, phase) {
      $$(".vf-said > div", host).forEach((d) => d.classList.toggle("vf-on", +d.dataset.k === k && +d.dataset.s === i));
      $$(".vf-notes > div", host).forEach((d) => d.classList.toggle("vf-on", +d.dataset.k === k));
      saidBox.dataset.phase = phase;
    }
    function setCtx(r, st) {
      const c = String(st.c || 0);
      r.dataset.ctx = c;
      $$("[data-front]", r).forEach((w) => w.classList.toggle("vf-front", w.dataset.front.split(" ").includes(c)));
      deskEl.dataset.app = APP[st.pill.app] || "notepad";
    }
    function reset(r) { r.classList.remove("vf-listening", "vf-writing", "vf-done"); }
    // an action that opens another app (Voice actions → Chrome) moves the taskbar focus there once it has run
    function focusAfter(st) { if (st.after) deskEl.dataset.app = APP[st.after] || deskEl.dataset.app; }
    function endState(k) {
      const r = scene(k); if (!r) return;
      const n = F[k].steps.length - 1, st = F[k].steps[n];
      reset(r); setCtx(r, st); say(k, n, "done");
      r.classList.add("vf-done"); focusAfter(st);
      pill.update(pillOpts(st)); pill.set("pasted", { words: st.words, label: st.label });
    }
    function showOnly(k) { $$(".vf-scene", host).forEach((s) => s.classList.toggle("vf-on", +s.dataset.k === k)); }
    // Play one feature: for each step, listening (the speaker's words, as input) → writing → pasted (output shows).
    async function play(k, { onDone } = {}) {
      const my = ++gen; current = k;
      showOnly(k);
      if (reduced) { endState(k); onDone && onDone(); return; }
      const r = scene(k);
      for (let i = 0; i < F[k].steps.length; i++) {
        const st = F[k].steps[i];
        reset(r); setCtx(r, st); say(k, i, "listening");
        pill.update(pillOpts(st)); pill.set("listening"); r.classList.add("vf-listening");
        await sleep(1700); if (my !== gen) return;
        r.classList.remove("vf-listening"); r.classList.add("vf-writing"); saidBox.dataset.phase = "writing"; pill.set("writing");
        await sleep(650); if (my !== gen) return;
        r.classList.remove("vf-writing"); r.classList.add("vf-done"); focusAfter(st); saidBox.dataset.phase = "done"; pill.set("pasted", { words: st.words, label: st.label });
        await sleep(i < F[k].steps.length - 1 ? 1900 : 3200); if (my !== gen) return;
      }
      onDone && onDone();
    }
    function stop() { gen++; }
    return { play, stop, endState, showOnly, get current() { return current; } };
  }

  /* ── Index + one stage ─────────────────────────────────────────────────────────────────────────────────── */
  let count = 0;
  function mount(host, opts = {}) {
    if (host._vaakFeatures) return host._vaakFeatures;
    const P = `vf${++count}`;
    const dark = opts.dark != null ? !!opts.dark : host.hasAttribute("data-dark");
    const device = opts.device || host.dataset.device || "";
    const tourOn = !reduced && !(opts.tour === false || host.dataset.tour === "off");
    host.classList.add("vf-root", dark ? "vf-dark" : "vf-light");
    if (device === "laptop") host.classList.add("vf-has-laptop");
    host.innerHTML = `<div class="vf-features">
      <div class="vf-idx">
        <ul class="vf-list" role="tablist" aria-orientation="vertical" aria-label="Features" data-fixed="${P}-list">${F.map((f, k) =>
          `<li role="presentation"><button class="vf-tab" type="button" role="tab" id="${P}-tab-${k}" aria-selected="false" aria-controls="${P}-stage" tabindex="-1" data-k="${k}">${ico(k)}<span class="vf-name">${esc(f.name)}</span></button></li>`).join("")}</ul>
      </div>
      <div class="vf-right">
        <div class="vf-head" data-fixed="${P}-head"><div class="vf-hds">${F.map((f, k) =>
          `<div class="vf-hd" data-k="${k}" aria-hidden="true"><h3>${esc(f.name)}</h3><p>${esc(f.desc)}</p></div>`).join("")}</div>${tourOn
          ? `<button class="vf-tour" type="button" aria-pressed="false" aria-label="Pause tour" title="Pause tour" data-fixed="${P}-tour"><span class="vf-b1">${ph("pause")}</span><span class="vf-b2">${ph("play")}</span></button>`
          : ""}</div>
        <div class="vf-stage" id="${P}-stage" role="tabpanel" aria-labelledby="${P}-tab-0"></div>
        <p class="vf-sr" aria-live="polite"></p>
      </div>
    </div>`;
    const panel = $(".vf-stage", host), head = $(".vf-head", host), list = $(".vf-list", host), live = $(".vf-sr", host), tourBtn = $(".vf-tour", host);
    const stage = makeStage(panel, `${P}-win`, { dark, device });
    const tabs = $$(".vf-tab", host);
    let active = 0, userPaused = !tourOn, visible = false, started = false, hoverT = 0;

    function mark(k) {
      tabs.forEach((t, i) => { t.setAttribute("aria-selected", String(i === k)); t.tabIndex = i === k ? 0 : -1; });
      $$(".vf-hd", head).forEach((d) => { const on = +d.dataset.k === k; d.classList.toggle("vf-on", on); d.setAttribute("aria-hidden", String(!on)); });
      // Narrow screens: the index is a horizontal chip row; keep the active chip in view (horizontal only, so the
      // tour never scrolls the page).
      if (list.scrollWidth > list.clientWidth + 1) {
        const t = tabs[k];
        list.scrollTo({ left: Math.max(0, t.offsetLeft - (list.clientWidth - t.offsetWidth) / 2), behavior: reduced ? "auto" : "smooth" });
      }
      panel.setAttribute("aria-labelledby", `${P}-tab-${k}`);
    }
    // aria-pressed = paused (the label stays "Pause tour", as a toggle's should); the tooltip names the next action.
    function syncTour() { if (tourBtn) { tourBtn.setAttribute("aria-pressed", String(userPaused)); tourBtn.title = userPaused ? "Play tour" : "Pause tour"; } }
    function select(k, { focus = false, user = false } = {}) {
      active = (k + F.length) % F.length;
      mark(active);
      if (focus) tabs[active].focus();
      if (user && !userPaused) { userPaused = true; syncTour(); }
      if (user) live.textContent = `${F[active].name}. ${F[active].desc}`;
      stage.play(active, { onDone: () => { if (!userPaused && visible) select(active + 1); } });
    }
    tabs.forEach((t, i) => {
      t.addEventListener("click", () => select(i, { user: true }));
      t.addEventListener("focus", () => { if (i !== active) select(i, { user: true }); });
      t.addEventListener("pointerenter", () => { clearTimeout(hoverT); hoverT = setTimeout(() => { if (i !== active) select(i, { user: true }); }, 140); });
      t.addEventListener("pointerleave", () => clearTimeout(hoverT));
    });
    list.addEventListener("keydown", (e) => {
      if (e.key === "ArrowDown" || e.key === "ArrowRight") { e.preventDefault(); select(active + 1, { focus: true, user: true }); }
      else if (e.key === "ArrowUp" || e.key === "ArrowLeft") { e.preventDefault(); select(active - 1, { focus: true, user: true }); }
      else if (e.key === "Home") { e.preventDefault(); select(0, { focus: true, user: true }); }
      else if (e.key === "End") { e.preventDefault(); select(F.length - 1, { focus: true, user: true }); }
    });
    if (tourBtn) tourBtn.addEventListener("click", () => {
      userPaused = !userPaused; syncTour();
      if (!userPaused) select(active + 1);
    });
    syncTour();

    // Before it is seen: the first feature's finished state. The tour only runs while the section is on screen.
    stage.showOnly(0); stage.endState(0); mark(0);
    new IntersectionObserver((es) => {
      visible = es[0].isIntersecting;
      if (visible && !started && !userPaused) { started = true; select(0); }
      else if (visible && !userPaused) select(active);
      else if (visible) stage.endState(active);  // paused (or no tour): show the finished state
      else stage.stop();
    }, { threshold: 0.35 }).observe($(".vf-features", host));

    const api = { select: (k) => select(k, { user: true }), stage };
    host._vaakFeatures = api;
    return api;
  }

  /* ── Copy buttons (fixed width; Copy/Copied stacked in one cell) ─────────────────────────────────────── */
  document.addEventListener("click", async (e) => {
    const b = e.target.closest && e.target.closest(".vf-copy"); if (!b) return;
    try { await navigator.clipboard.writeText(b.dataset.copyText || ""); } catch (_) { /* file:// may block the clipboard; the label still confirms */ }
    b.dataset.on = "true"; clearTimeout(b._t); b._t = setTimeout(() => { b.dataset.on = "false"; }, 1600);
  });

  function init() {
    if (!document.getElementById("ph-sprite")) console.warn("vaak features: load ./scripts/icons.js before features.js; its icons are #ph-* symbols.");
    $$("[data-features]").forEach((el) => mount(el));
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();

  window.VaakFeatures = { mount, makeStage, data: F, pillOpts };
})();
