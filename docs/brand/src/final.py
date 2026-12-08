"""vaak mark finalists, with size masters, and a size-ladder test sheet.

Masters: 'large' (>= 48 px) keeps the full proportions; 'small' (16-32 px) enlarges the glyph inside the tile, thickens
nothing (outlines are the font's), but grows the bindu so it stays one or more whole pixels at 16 px.
"""
import sys, os
sys.path.insert(0, ".")
from concepts import INK, PAPER, LIVE, ROZHA, TIRO, ANEK, svg
from concepts import _split
from glyphs import contours, bounds, place

TILE_R = 228


def group(font, name, loc, box, r_frac, gap_frac, fg, dot, dy=0):
    """व + bindu fitted as one group into box=(w,h), centred on the 1024 tile (dy nudges optically)."""
    cs = contours(font, name, loc)
    xmin, ymin, xmax, ymax = bounds(cs)
    gw0, gh0 = xmax - xmin, ymax - ymin
    # in glyph units: dot radius & gap relative to glyph height
    r0, gap0 = gh0 * r_frac, gh0 * gap_frac
    W0 = gw0 + gap0 + 2 * r0
    s = min(box[0] / W0, box[1] / gh0)
    W, H = W0 * s, gh0 * s
    x0 = 512 - W / 2
    top = 512 - H / 2 + dy
    d = place(cs, s, x0 - xmin * s, top + ymax * s)
    cx = x0 + (gw0 + gap0 + r0) * s
    cy = top + H - r0 * s
    return f'<path d="{d}" fill="{fg}"/><circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r0 * s:.1f}" fill="{dot}"/>'


def chandra(font, name, loc, fg, dot, cup_w=560, r=104, nest=0.62):
    dotc, cres = _split(font, name, loc)
    xmin, ymin, xmax, ymax = bounds([cres])
    s = cup_w / (xmax - xmin); h = (ymax - ymin) * s
    block = r * 2 * (1 - nest) + h
    top = 512 - block / 2
    cres_top = top + r * 2 * (1 - nest)
    d = place([cres], s, 512 - cup_w / 2 - xmin * s, cres_top + ymax * s)
    return f'<path d="{d}" fill="{fg}"/><circle cx="512" cy="{cres_top + r * (2 * nest - 1):.1f}" r="{r}" fill="{dot}"/>'


A = {"wght": 650, "wdth": 100}
FINALISTS = {
    # key: (label, large-master fn, small-master fn)
    "akshara-anek": ("व. · Anek Devanagari",
                     lambda fg, dot: group(ANEK, "Va.dv", A, (600, 520), 0.135, 0.07, fg, dot, -6),
                     lambda fg, dot: group(ANEK, "Va.dv", {"wght": 720, "wdth": 100}, (760, 640), 0.19, 0.05, fg, dot, -4)),
    "akshara-rozha": ("व. · Rozha One",
                      lambda fg, dot: group(ROZHA, "uni0935", None, (600, 520), 0.12, 0.08, fg, dot, -6),
                      lambda fg, dot: group(ROZHA, "uni0935", None, (760, 640), 0.18, 0.05, fg, dot, -4)),
    "chandrabindu": ("ँ · Chandrabindu (Rozha One)",
                     lambda fg, dot: chandra(ROZHA, "uni0901", None, fg, dot),
                     lambda fg, dot: chandra(ROZHA, "uni0901", None, fg, dot, cup_w=760, r=150)),
}


def tile_svg(fn, size, bg=INK, fg=PAPER, dot=LIVE):
    return svg(f'<rect width="1024" height="1024" rx="{TILE_R}" fill="{bg}"/>' + fn(fg, dot), size=size)


def bare_svg(fn, size, fg, dot):
    return svg(fn(fg, dot), size=size)


if __name__ == "__main__":
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    for k, (label, big, small) in FINALISTS.items():
        open(f"{out}/{k}-1024.svg", "w").write(tile_svg(big, 1024))
        open(f"{out}/{k}-small.svg", "w").write(tile_svg(small, 1024))
        # tray glyphs: no tile, monochrome glyph (white on dark taskbar / ink on light) + state dot
        open(f"{out}/{k}-tray-dark.svg", "w").write(bare_svg(small, 1024, "#ffffff", LIVE))
        open(f"{out}/{k}-tray-light.svg", "w").write(bare_svg(small, 1024, "#1b1b1b", LIVE))
