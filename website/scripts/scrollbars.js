/* Floating scrollbars (decision at the time of build: no native scrollbars anywhere).
   Hides every native scrollbar and draws thin overlay thumbs — vertical and horizontal — for the page and for any
   element that scrolls. Thumbs fade in while scrolling or when the pointer is over the scroller, and can be dragged.
   Scrolling itself stays native (wheel, touch, keyboard, scroll-snap all unchanged); only the visuals change.

   Theme per page:  :root { --fsb-thumb: rgba(…); --fsb-thumb-hover: rgba(…); }
   Load once, after the page's own scripts:  <script src="./shared/scrollbars.js"></script>
   Elements created later (e.g. by a demo) are picked up on the next window resize or by calling
   window.VaakScrollbars.scan(). */
(function () {
  const doc = document.documentElement;
  doc.classList.add("fsb");
  const css = document.createElement("style");
  css.textContent = `
    html.fsb, html.fsb * { scrollbar-width: none; }
    html.fsb ::-webkit-scrollbar { display: none; width: 0; height: 0; }
    .fsb-thumb { position: fixed; z-index: 2147483000; border-radius: 99px; opacity: 0; pointer-events: none;
      background: var(--fsb-thumb, rgba(128, 134, 148, .55)); box-shadow: 0 0 0 1px rgba(255, 255, 255, .18);
      transition: opacity .25s ease, width .15s ease, height .15s ease, background .15s ease; touch-action: none; }
    .fsb-thumb.on { opacity: 1; pointer-events: auto; }
    .fsb-thumb:hover, .fsb-thumb.drag { background: var(--fsb-thumb-hover, rgba(128, 134, 148, .8)); }
    .fsb-thumb.v { width: 6px; } .fsb-thumb.v:hover, .fsb-thumb.v.drag { width: 9px; }
    .fsb-thumb.h { height: 6px; } .fsb-thumb.h:hover, .fsb-thumb.h.drag { height: 9px; }
    @media (prefers-reduced-motion: reduce) { .fsb-thumb { transition: none; } }`;
  document.head.appendChild(css);

  const INSET = 3, MIN = 28;
  const bars = new Map(); // scroller -> { v, h, hideT, hover }

  const isPage = (el) => el === document.scrollingElement;
  function scrolls(el) {
    const cs = getComputedStyle(el);
    const y = /(auto|scroll)/.test(cs.overflowY) && el.scrollHeight > el.clientHeight + 1;
    const x = /(auto|scroll)/.test(cs.overflowX) && el.scrollWidth > el.clientWidth + 1;
    return y || x;
  }
  function thumb(kind, el) {
    const t = document.createElement("div");
    t.className = "fsb-thumb " + kind;
    t.setAttribute("aria-hidden", "true");
    document.body.appendChild(t);
    t.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      t.setPointerCapture(e.pointerId);
      t.classList.add("drag");
      const start = kind === "v" ? e.clientY : e.clientX;
      const s0 = kind === "v" ? el.scrollTop : el.scrollLeft;
      const r = rect(el);
      const track = kind === "v" ? r.height : r.width;
      const content = kind === "v" ? el.scrollHeight : el.scrollWidth;
      const ratio = content / track;
      const move = (ev) => {
        const d = ((kind === "v" ? ev.clientY : ev.clientX) - start) * ratio;
        if (kind === "v") el.scrollTop = s0 + d; else el.scrollLeft = s0 + d;
      };
      const up = () => { t.classList.remove("drag"); t.removeEventListener("pointermove", move); hideSoon(el); };
      t.addEventListener("pointermove", move);
      t.addEventListener("pointerup", up, { once: true });
      t.addEventListener("pointercancel", up, { once: true });
    });
    return t;
  }
  function rect(el) {
    if (isPage(el)) return { top: 0, left: 0, width: innerWidth, height: innerHeight, bottom: innerHeight, right: innerWidth };
    return el.getBoundingClientRect();
  }
  function place(el) {
    const b = bars.get(el); if (!b) return;
    const r = rect(el);
    const visible = r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth;
    // vertical
    const vh = el.clientHeight, sh = el.scrollHeight;
    if (visible && sh > vh + 1) {
      const len = Math.max(MIN, (vh / sh) * (r.height - INSET * 2));
      const pos = (el.scrollTop / (sh - vh)) * (r.height - INSET * 2 - len);
      Object.assign(b.v.style, { display: "", height: len + "px", top: r.top + INSET + pos + "px", right: innerWidth - r.right + INSET + "px" });
    } else b.v.style.display = "none";
    // horizontal
    const vw = el.clientWidth, sw = el.scrollWidth;
    if (visible && sw > vw + 1 && !isPage(el)) {
      const len = Math.max(MIN, (vw / sw) * (r.width - INSET * 2));
      const pos = (el.scrollLeft / (sw - vw)) * (r.width - INSET * 2 - len);
      Object.assign(b.h.style, { display: "", width: len + "px", left: r.left + INSET + pos + "px", bottom: innerHeight - r.bottom + INSET + "px" });
    } else b.h.style.display = "none";
  }
  function show(el) {
    const b = bars.get(el); if (!b) return;
    place(el);
    b.v.classList.add("on"); b.h.classList.add("on");
    hideSoon(el);
  }
  function hideSoon(el) {
    const b = bars.get(el); if (!b) return;
    clearTimeout(b.hideT);
    b.hideT = setTimeout(() => {
      if (b.hover || b.v.classList.contains("drag") || b.h.classList.contains("drag")) return hideSoon(el);
      b.v.classList.remove("on"); b.h.classList.remove("on");
    }, 1100);
  }
  function add(el) {
    if (bars.has(el)) return;
    const b = { v: thumb("v", el), h: thumb("h", el), hideT: 0, hover: false };
    bars.set(el, b);
    const target = isPage(el) ? window : el;
    target.addEventListener("scroll", () => show(el), { passive: true });
    if (!isPage(el)) {
      el.addEventListener("pointerenter", () => { b.hover = true; show(el); });
      el.addEventListener("pointerleave", () => { b.hover = false; hideSoon(el); });
    }
    [b.v, b.h].forEach((t) => {
      t.addEventListener("pointerenter", () => { b.hover = true; show(el); });
      t.addEventListener("pointerleave", () => { b.hover = false; hideSoon(el); });
    });
  }
  function scan() {
    add(document.scrollingElement);
    document.querySelectorAll("body *").forEach((el) => {
      if (el.classList.contains("fsb-thumb") || el.closest("svg")) return;
      if (scrolls(el)) add(el);
    });
    bars.forEach((_, el) => place(el));
  }
  // Page scrolls move every element's thumb with it.
  addEventListener("scroll", () => bars.forEach((b, el) => { if (b.v.classList.contains("on") || b.h.classList.contains("on")) place(el); }), { passive: true });
  let rz = 0;
  addEventListener("resize", () => { clearTimeout(rz); rz = setTimeout(scan, 200); });
  // Show the page thumb near the right edge even before the first scroll.
  addEventListener("pointermove", (e) => {
    if (innerWidth - e.clientX < 18) { const b = bars.get(document.scrollingElement); if (b) { b.hover = true; show(document.scrollingElement); b.hover = false; } }
  }, { passive: true });
  if (document.readyState === "complete") scan(); else addEventListener("load", () => { scan(); setTimeout(scan, 1500); });
  window.VaakScrollbars = { scan };
})();
