import sys; sys.path.insert(0, ".")
from concepts import *
from concepts import _split
from glyphs import contours, bounds, place
ANEKL = FONTS + "AnekLatin[wdth,wght].ttf"

def ak(fg, dot, font, name, loc=None, gw=600, r=None, gap=None, oy=0):
    """व + bindu as a group gw wide, optically centred (group centre a hair left, because the dot is light)."""
    cs = contours(font, name, loc)
    xmin, ymin, xmax, ymax = bounds(cs)
    # stem weight estimate from rightmost 12% of glyph → choose dot to match stem
    r = r or gw * 0.075
    gap = gap if gap is not None else r * 0.55
    w = gw - 2 * r - gap
    s = w / (xmax - xmin); h = (ymax - ymin) * s
    ox = 512 - gw / 2 + 12 - xmin * s
    top = 512 - h / 2 + oy
    d = place(cs, s, ox, top + ymax * s)
    return f'<path d="{d}" fill="{fg}"/><circle cx="{ox + xmax * s + gap + r:.1f}" cy="{top + h - r:.1f}" r="{r:.1f}" fill="{dot}"/>'

def mic(fg, dot, font=ROZHA, name="uni0901", cup_w=470, r=118):
    dotc, cres = _split(font, name)
    xmin, ymin, xmax, ymax = bounds([cres])
    s = cup_w / (xmax - xmin); h = (ymax - ymin) * s
    top = 200
    cy = top + r
    cres_top = cy + r * 0.05
    ox = 512 - cup_w / 2 - xmin * s
    d = place([cres], s, ox, cres_top + ymax * s)
    stem_top = cres_top + h - 8
    return (f'<path d="{d}" fill="{fg}"/><circle cx="512" cy="{cy}" r="{r}" fill="{dot}"/>'
            f'<rect x="{512-22}" y="{stem_top:.0f}" width="44" height="{790 - stem_top:.0f}" fill="{fg}"/>'
            f'<rect x="{512-120}" y="790" width="240" height="44" rx="0" fill="{fg}"/>')

def hybrid(fg, dot, wght=640):
    """Latin v hanging from a Devanagari shirorekha; bindu at the baseline like व."""
    cs = contours(ANEKL, "v", {"wght": wght, "wdth": 100})
    xmin, ymin, xmax, ymax = bounds(cs)
    w = 430; s = w / (xmax - xmin); h = (ymax - ymin) * s
    bar_h = 62; bar_w = 600
    top = 512 - (h + bar_h - 6) / 2
    ox = 512 - bar_w / 2 + (bar_w - w) / 2 - 50 - xmin * s
    d = place(cs, s, ox, top + bar_h - 6 + ymax * s)
    r = 50
    return (f'<rect x="{512 - bar_w/2 - 50:.0f}" y="{top:.0f}" width="{bar_w}" height="{bar_h}" fill="{fg}"/>'
            f'<path d="{d}" fill="{fg}"/><circle cx="{512 + bar_w/2 - 50 - r:.0f}" cy="{top + bar_h - 6 + h - r:.0f}" r="{r}" fill="{dot}"/>')

A = {"wght": 650, "wdth": 100}
V = [
 ("ak-rozha", lambda f, d: ak(f, d, ROZHA, "uni0935", gw=600, oy=-10)),
 ("ak-anek", lambda f, d: ak(f, d, ANEK, "Va.dv", A, gw=590)),
 ("ak-anek-heavy", lambda f, d: ak(f, d, ANEK, "Va.dv", {"wght": 760, "wdth": 100}, gw=600)),
 ("ak-tiro", lambda f, d: ak(f, d, TIRO, "dVa", gw=600)),
 ("mic", mic),
 ("hybrid", hybrid),
]
if __name__ == "__main__":
  import os
  os.makedirs("r3", exist_ok=True)
  for k, fn in V:
    open(f"r3/{k}-t.svg", "w").write(svg(f'<rect width="1024" height="1024" rx="228" fill="{INK}"/>' + fn(PAPER, LIVE)))
    open(f"r3/{k}-b.svg", "w").write(svg(fn(INK, LIVE), bg=PAPER))
  print(" ".join(k for k, _ in V))
