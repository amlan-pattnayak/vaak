import { useEffect, useRef } from "react";
import rough from "roughjs";

/** Hand-drawn rough.js underline with a fixed seed so it never wiggles on resize. */
export function RoughUnderline({
  children,
  color = "#e5483b",
  seed = 14,
  className = "",
}: {
  children: React.ReactNode;
  color?: string;
  seed?: number;
  className?: string;
}) {
  const wrapRef = useRef<HTMLSpanElement>(null);
  const svgRef = useRef<SVGSVGElement>(null);

  useEffect(() => {
    const wrap = wrapRef.current;
    const svg = svgRef.current;
    if (!wrap || !svg) return;

    const draw = () => {
      const w = Math.max(40, wrap.offsetWidth);
      const h = 14;
      svg.setAttribute("viewBox", `0 0 ${w} ${h}`);
      svg.setAttribute("width", String(w));
      svg.setAttribute("height", String(h));
      while (svg.firstChild) svg.removeChild(svg.firstChild);

      const rc = rough.svg(svg);
      const line = rc.path(`M 3 9 Q ${w * 0.45} 4 ${w - 3} 8`, {
        stroke: color,
        strokeWidth: 2.6,
        roughness: 1.35,
        bowing: 1.2,
        seed,
      });
      svg.appendChild(line);
    };

    draw();
    const ro = new ResizeObserver(draw);
    ro.observe(wrap);
    return () => ro.disconnect();
  }, [color, seed]);

  return (
    <span ref={wrapRef} className={`relative inline-block ${className}`}>
      <span className="relative z-10">{children}</span>
      <svg
        ref={svgRef}
        aria-hidden="true"
        className="pointer-events-none absolute -bottom-1.5 left-0 w-full overflow-visible"
      />
    </span>
  );
}

/** Hand-drawn rough.js oval highlight around a short metric or calibrated word. */
export function RoughCircle({
  children,
  color = "#3ccb6b",
  seed = 29,
  className = "",
}: {
  children: React.ReactNode;
  color?: string;
  seed?: number;
  className?: string;
}) {
  const wrapRef = useRef<HTMLSpanElement>(null);
  const svgRef = useRef<SVGSVGElement>(null);

  useEffect(() => {
    const wrap = wrapRef.current;
    const svg = svgRef.current;
    if (!wrap || !svg) return;

    const draw = () => {
      const w = Math.max(48, wrap.offsetWidth + 18);
      const h = Math.max(30, wrap.offsetHeight + 12);
      svg.setAttribute("viewBox", `0 0 ${w} ${h}`);
      svg.setAttribute("width", String(w));
      svg.setAttribute("height", String(h));
      while (svg.firstChild) svg.removeChild(svg.firstChild);

      const rc = rough.svg(svg);
      const ellipse = rc.ellipse(w / 2, h / 2, w - 6, h - 6, {
        stroke: color,
        strokeWidth: 2,
        roughness: 1.4,
        bowing: 1.3,
        seed,
      });
      svg.appendChild(ellipse);
    };

    draw();
    const ro = new ResizeObserver(draw);
    ro.observe(wrap);
    return () => ro.disconnect();
  }, [color, seed]);

  return (
    <span ref={wrapRef} className={`relative inline-block px-1.5 ${className}`}>
      <span className="relative z-10">{children}</span>
      <svg
        ref={svgRef}
        aria-hidden="true"
        className="pointer-events-none absolute -left-[9px] -top-[6px] overflow-visible"
      />
    </span>
  );
}

/** Hand-drawn curved arrow pointing toward an interactive callout. */
export function RoughArrow({
  color = "#6b707a",
  seed = 41,
  className = "",
}: {
  color?: string;
  seed?: number;
  className?: string;
}) {
  const svgRef = useRef<SVGSVGElement>(null);

  useEffect(() => {
    const svg = svgRef.current;
    if (!svg) return;
    while (svg.firstChild) svg.removeChild(svg.firstChild);
    const rc = rough.svg(svg);
    svg.appendChild(
      rc.path("M 6 6 C 14 26, 30 32, 48 30", {
        stroke: color,
        strokeWidth: 1.7,
        roughness: 1.2,
        seed,
      })
    );
    svg.appendChild(
      rc.path("M 41 24 L 49 30 L 41 36", {
        stroke: color,
        strokeWidth: 1.7,
        roughness: 1.0,
        seed: seed + 1,
      })
    );
  }, [color, seed]);

  return (
    <svg
      ref={svgRef}
      width="56"
      height="42"
      viewBox="0 0 56 42"
      aria-hidden="true"
      className={`overflow-visible ${className}`}
    />
  );
}
