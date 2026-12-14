/* Round 3 shared behaviour: the "What makes vaak different" carousel and the Indian-languages strip.
   Pages own the look (theme the classes in shared/r3.css); this file owns behaviour so all four options act alike.

   Carousel markup:
     <section data-carousel aria-roledescription="carousel" aria-label="What makes vaak different">
       <div class="car-track" tabindex="0">
         <article class="car-slide" data-fixed="slide-1">…</article> …
       </div>
       <button type="button" data-car-prev aria-label="Previous">…</button>
       <span data-car-count></span>
       <button type="button" data-car-next aria-label="Next">…</button>
     </section>
   - Arrow keys work only while focus is inside the carousel. No autoplay. Swipe = native scroll-snap.
   - The counter ("3 / 8") lives in a fixed-width slot (see r3.css) so it never resizes anything.

   Language strip markup:  <div class="lang-strip" data-lang-strip data-fixed="lang-strip"></div>
   - Filled from window.VAAK_LANGS (shared/languages.js); each name in <bdi> so RTL names don't reorder neighbours.
   - Scrolls slowly as a marquee; paused off screen, on hover/focus, and replaced by a static, swipeable row under
     prefers-reduced-motion. */
(function () {
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;

  function initCarousel(root) {
    const track = root.querySelector(".car-track");
    const slides = [...root.querySelectorAll(".car-slide")];
    // Controls may sit inside the carousel or in its section's heading row (option C puts them beside the h2).
    const scope = root.closest("section") || root.parentElement || root;
    const pick = (sel) => root.querySelector(sel) || scope.querySelector(sel);
    const prev = pick("[data-car-prev]");
    const next = pick("[data-car-next]");
    const count = pick("[data-car-count]");
    if (!track || !slides.length) return;
    slides.forEach((s, i) => {
      s.setAttribute("role", "group");
      s.setAttribute("aria-roledescription", "slide");
      if (!s.getAttribute("aria-label")) s.setAttribute("aria-label", `${i + 1} of ${slides.length}`);
    });
    let idx = 0;
    const step = () => slides.length > 1 ? slides[1].offsetLeft - slides[0].offsetLeft : track.clientWidth;
    function current() { return Math.max(0, Math.min(slides.length - 1, Math.round(track.scrollLeft / step()))); }
    function paint() {
      idx = current();
      if (count) count.textContent = `${idx + 1} / ${slides.length}`;
      const atEnd = track.scrollLeft + track.clientWidth >= track.scrollWidth - 2;
      if (prev) prev.disabled = idx === 0 && track.scrollLeft < 2;
      if (next) next.disabled = atEnd;
      slides.forEach((s, i) => s.classList.toggle("is-current", i === idx));
      root.dispatchEvent(new CustomEvent("carousel:change", { detail: { index: idx, slide: slides[idx] } }));
    }
    function go(i) {
      i = Math.max(0, Math.min(slides.length - 1, i));
      track.scrollTo({ left: slides[i].offsetLeft - slides[0].offsetLeft, behavior: reduced ? "auto" : "smooth" });
    }
    prev && prev.addEventListener("click", () => go(idx - 1));
    next && next.addEventListener("click", () => go(idx + 1));
    const onKey = (e) => {
      if (e.target.closest("input,textarea,select,[contenteditable]")) return;
      if (e.key === "ArrowRight") { e.preventDefault(); go(idx + 1); }
      else if (e.key === "ArrowLeft") { e.preventDefault(); go(idx - 1); }
      else if (e.key === "Home") { e.preventDefault(); go(0); }
      else if (e.key === "End") { e.preventDefault(); go(slides.length - 1); }
    };
    root.addEventListener("keydown", onKey);
    let raf = 0;
    track.addEventListener("scroll", () => { cancelAnimationFrame(raf); raf = requestAnimationFrame(paint); }, { passive: true });
    addEventListener("resize", () => { cancelAnimationFrame(raf); raf = requestAnimationFrame(paint); });
    paint();
    root.vaakCarousel = { go, get index() { return idx; } };
  }

  function initStrip(el) {
    const langs = window.VAAK_LANGS || [];
    const item = (l) =>
      `<li><bdi lang="${l.code}"${l.rtl ? ' dir="rtl"' : ""} class="${l.deva ? "deva" : ""}">${l.native}</bdi>` +
      `<span class="lang-en">${l.english}</span></li>`;
    const list = langs.map(item).join("");
    el.setAttribute("role", "region");
    if (!el.getAttribute("aria-label")) el.setAttribute("aria-label", `The ${langs.length} scheduled languages of India`);
    if (reduced) {
      el.classList.add("is-static");
      el.innerHTML = `<ul class="lang-row">${list}</ul>`;
      el.tabIndex = 0;
      return;
    }
    // Duplicate once for a seamless loop; the copy is hidden from assistive tech.
    el.innerHTML = `<div class="lang-run"><ul class="lang-row">${list}</ul><ul class="lang-row" aria-hidden="true">${list}</ul></div>`;
    if ("IntersectionObserver" in window) {
      new IntersectionObserver((es) => el.classList.toggle("is-offscreen", !es[0].isIntersecting)).observe(el);
    }
  }

  function init() {
    document.querySelectorAll("[data-carousel]").forEach(initCarousel);
    document.querySelectorAll("[data-lang-strip]").forEach(initStrip);
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
  window.VaakR3 = { initCarousel, initStrip };
})();
