/* vaak landing prototypes: the pill, as a tiny controller every option can reuse.
   const p = VaakPill.mount(el, { app: "Chrome", mode: "PROSE", dark: false, cloud: false });
   p.set("listening") | p.set("writing") | p.set("pasted", { words: 14 }) | p.set("idle")
   p.update({ app, mode, cloud, dark })
   Meter motion runs only while listening AND on screen (IntersectionObserver), and not at all
   under prefers-reduced-motion (keeps CPU-only software rendering smooth without a GPU).
   Icons: the Settings app's Phosphor glyphs (app-window, magic-wand, check, bold as the app draws its pill) when
   shared/icons.js is loaded; otherwise the built-in fallbacks below. */
(function () {
  const ICON_WIN = '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true"><rect x="1.5" y="2.5" width="13" height="11" rx="1.6"/><path d="M1.5 5.5h13"/><path d="M3.6 4h.01M5.4 4h.01"/></svg>';
  const ICON_WAND = '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><path d="M2.5 13.5l7-7"/><path d="M8.5 5.5l2 2"/><path d="M11.5 1.8v2M10.5 2.8h2M13.6 5.2v1.6M12.8 6h1.6M5.2 1.6v1.6M4.4 2.4H6"/></svg>';
  const ICON_CHECK = '<svg class="check" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3.5 9.5l3.6 3.6 7.4-8.2"/></svg>';
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

  const PH = (n, cls) => `<svg class="ph${cls ? " " + cls : ""}" aria-hidden="true"><use href="#ph-${n}"/></svg>`;
  const phOn = () => !!document.getElementById("ph-sprite");

  function render(o, phase, extra) {
    const win = phOn() ? PH("app-window-bold") : ICON_WIN, wand = phOn() ? PH("magic-wand-bold") : ICON_WAND;
    const check = phOn() ? PH("check-bold", "check") : ICON_CHECK;
    const chips =
      (o.app ? `<span class="chip">${win}${esc(o.app)}</span>` : "") +
      (o.mode && phase !== "pasted" ? `<span class="chip">${wand}${esc(o.mode)}</span>` : "") +
      (o.cloud && phase !== "pasted" ? `<span class="chip cloud">Cloud</span>` : "");
    if (phase === "pasted") {
      const w = extra && extra.words != null ? ` <small>· ${extra.words} ${extra.words === 1 ? "word" : "words"}</small>` : "";
      return `${check}<span class="state">${esc((extra && extra.label) || "Pasted")}${w}</span>${chips}`;
    }
    const label = phase === "writing" ? "Writing" : phase === "copied" ? "Copied" : "Listening";
    return `<span class="lamp"></span><span class="meter"><i></i><b></b></span><span class="state">${label}</span>${chips}`;
  }

  function mount(el, opts) {
    const o = Object.assign({ app: "Chrome", mode: "PROSE", dark: false, cloud: false }, opts || {});
    let phase = "listening", extra = null, raf = 0, visible = true, t0 = performance.now(), peak = 0, peakAt = 0;
    el.classList.add("vpill");
    el.setAttribute("role", "status");
    el.setAttribute("aria-live", "polite");

    function paint() {
      el.classList.toggle("dark", !!o.dark);
      el.classList.toggle("cloud", !!o.cloud);
      el.dataset.phase = phase;
      el.style.visibility = phase === "idle" ? "hidden" : "";
      el.innerHTML = render(o, phase, extra);
      loop();
    }
    function tick(now) {
      raf = 0;
      if (phase !== "listening" || !visible) return;
      const t = (now - t0) / 1000;
      // speech-like envelope: syllables (~5 Hz) inside phrases (~0.6 Hz), never fully silent
      const syl = Math.max(0, Math.sin(t * 31) * 0.5 + Math.sin(t * 17.3) * 0.35);
      const phr = 0.55 + 0.45 * Math.sin(t * 3.7 + Math.sin(t * 1.3));
      const lvl = Math.min(1, 0.12 + syl * phr * 0.95);
      if (lvl >= peak || now - peakAt > 700) { peak = lvl; peakAt = now; }   // 0.7 s peak hold, as in the HUD
      el.style.setProperty("--lvl", (lvl * 100).toFixed(1) + "%");
      el.style.setProperty("--peak", Math.min(95, peak * 100).toFixed(1) + "%");
      raf = requestAnimationFrame(tick);
    }
    function loop() {
      if (reduced) { el.style.setProperty("--lvl", "58%"); el.style.setProperty("--peak", "72%"); return; }
      if (!raf && phase === "listening" && visible) raf = requestAnimationFrame(tick);
    }
    if ("IntersectionObserver" in window) {
      new IntersectionObserver((es) => { visible = es[0].isIntersecting; loop(); }).observe(el);
    }
    paint();
    return {
      set(p, x) { phase = p; extra = x || null; paint(); },
      update(patch) { Object.assign(o, patch); paint(); },
      get phase() { return phase; },
      el,
    };
  }

  /* Type text into an element at a human-ish cadence. Returns a cancel fn.
     Under reduced motion it writes instantly. */
  function typeInto(el, text, { cps = 38, onDone } = {}) {
    if (reduced) { el.textContent = text; onDone && onDone(); return () => {}; }
    let i = 0, alive = true, timer = 0;
    const step = () => {
      if (!alive) return;
      i = Math.min(text.length, i + 1 + (Math.random() < 0.25 ? 1 : 0));
      el.textContent = text.slice(0, i);
      if (i < text.length) timer = setTimeout(step, 1000 / cps * (text[i - 1] === " " ? 1.6 : 1));
      else onDone && onDone();
    };
    step();
    return () => { alive = false; clearTimeout(timer); };
  }

  window.VaakPill = { mount, typeInto, icons: { win: ICON_WIN, wand: ICON_WAND, check: ICON_CHECK }, reduced };
})();
