"""vaak icon concepts. Every Devanagari form is a real OFL font outline (see glyphs.py); only the geometry of
non-letter marks (the sprout, rings) is drawn by hand. Each concept returns SVG for a 1024x1024 box."""
import math, sys
sys.path.insert(0, ".")
from glyphs import contours, bounds, fit, place

import os
FONTS = os.environ.get("VAAK_FONTS", os.path.join(os.path.dirname(__file__), "..", "fonts")) + "/"
ROZHA = FONTS + "RozhaOne-Regular.ttf"
TIRO = FONTS + "TiroDevanagariSanskrit-Regular.ttf"
ANEK = FONTS + "AnekDevanagari[wdth,wght].ttf"

INK, PAPER, LIVE = "#16171a", "#fbfbfc", "#d9342a"


def _split(path, name, loc=None):
    cs = contours(path, name, loc)
    area = lambda c: (lambda b: (b[2] - b[0]) * (b[3] - b[1]))(bounds([c]))
    cs.sort(key=area)
    return cs  # small first


# ── 1. Chandrabindu: the crescent (nāda) cradling the bindu. Also reads as a microphone in its yoke. ─────────
def chandrabindu(fg, dot, font=ROZHA, name="uni0901", loc=None, cup_w=600, dot_scale=1.0):
    dotc, cres = _split(font, name, loc)
    xmin, ymin, xmax, ymax = bounds([cres])
    s = cup_w / (xmax - xmin)
    h = (ymax - ymin) * s
    # vertical layout: dot sits in the cup; total block centred optically a touch below centre
    dot_r = 118 * dot_scale
    gap = 34
    block_h = dot_r * 2 + gap + h * 0.62  # crescent's upper tips rise beside the dot
    top = 512 - block_h / 2 + 10
    cy = top + dot_r
    cres_top = cy + dot_r + gap - h * 0.38 - (h - h)  # tips rise beside the dot
    ox = 512 - cup_w / 2 - xmin * s
    oy = cres_top + ymax * s
    d = place([cres], s, ox, oy)
    return f'<path d="{d}" fill="{fg}"/><circle cx="512" cy="{cy:.1f}" r="{dot_r}" fill="{dot}"/>'


# ── 2. Akshara: the letter व (va) itself, Rozha One, with the bindu as the lamp beside its stem. ─────────────
def akshara(fg, dot, font=ROZHA, name="uni0935", loc=None, w=560):
    cs = contours(font, name, loc)
    xmin, ymin, xmax, ymax = bounds(cs)
    s = w / (xmax - xmin)
    h = (ymax - ymin) * s
    ox = 512 - w / 2 - xmin * s - 40
    top = 512 - h / 2 + 20
    d = place(cs, s, ox, top + ymax * s)
    # bindu: anusvara position is above the headline; we put the lamp at the foot of the stem instead,
    # where a full stop would sit, so the letter still reads va (not vaṃ)
    stem_right = ox + xmax * s
    r = 62
    return f'<path d="{d}" fill="{fg}"/><circle cx="{stem_right + r + 28:.1f}" cy="{top + h - r:.1f}" r="{r}" fill="{dot}"/>'


# ── 3. Ankur (sprout): Vāk unfolds from the bindu like a seed (Yoga-kuṇḍalī Upaniṣad). Two leaves make a V. ──
def ankur(fg, dot, spread=27, length=470, width=150, seed_r=92):
    cx, cy = 512, 742
    out = []
    for sgn in (-1, 1):
        a = math.radians(90 + sgn * spread)  # measured from +x, y up
        ux, uy = math.cos(a), -math.sin(a)  # y-down
        px, py = -uy, ux
        base = (cx + ux * (seed_r + 26), cy + uy * (seed_r + 26))
        tip = (cx + ux * length, cy + uy * length)
        # asymmetric leaf: belly toward the outside, flatter inside, broad-nib feel
        m1 = (base[0] + ux * length * 0.42 + px * width * sgn * -0.95, base[1] + uy * length * 0.42 + py * width * sgn * -0.95)
        m2 = (base[0] + ux * length * 0.50 + px * width * sgn * 0.38, base[1] + uy * length * 0.50 + py * width * sgn * 0.38)
        out.append(f'<path d="M{base[0]:.1f} {base[1]:.1f} Q{m1[0]:.1f} {m1[1]:.1f} {tip[0]:.1f} {tip[1]:.1f} '
                   f'Q{m2[0]:.1f} {m2[1]:.1f} {base[0]:.1f} {base[1]:.1f}Z" fill="{fg}"/>')
    out.append(f'<circle cx="{cx}" cy="{cy}" r="{seed_r}" fill="{dot}"/>')
    return "".join(out)


# ── 4. Nāda: parā → vaikharī. The bindu and three widening crescents, the four levels of speech. ─────────────
def nada(fg, dot, font=ROZHA, name="uni0901"):
    dotc, cres = _split(font, name)
    xmin, ymin, xmax, ymax = bounds([cres])
    parts = []
    widths = [300, 470, 640]
    y = 470
    r = 70
    parts.append(f'<circle cx="512" cy="{y - 150}" r="{r}" fill="{dot}"/>')
    for i, w in enumerate(widths):
        s = w / (xmax - xmin)
        ox = 512 - w / 2 - xmin * s
        oy = y - 150 + r + 10 + i * 120 + ymax * s - (ymax - ymin) * s * 0.55
        parts.append(f'<path d="{place([cres], s, ox, oy)}" fill="{fg}" opacity="{1 - i * 0.0}"/>')
    return "".join(parts)


CONCEPTS = {
    "chandrabindu": chandrabindu,
    "akshara": akshara,
    "ankur": ankur,
    "nada": nada,
}

TILE_R = 228  # Windows/macOS-ish squircle-ish corner on 1024


def tile(mark_fn, bg=INK, fg=PAPER, dot=LIVE, **kw):
    return (f'<rect width="1024" height="1024" rx="{TILE_R}" fill="{bg}"/>' + mark_fn(fg, dot, **kw))


def svg(inner, size=1024, view=1024, bg=None):
    b = f'<rect width="100%" height="100%" fill="{bg}"/>' if bg else ""
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 {view} {view}">'
            f'{b}{inner}</svg>')


if __name__ == "__main__":
    import os
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    for k, fn in CONCEPTS.items():
        open(f"{out}/{k}-tile.svg", "w").write(svg(tile(fn)))
        open(f"{out}/{k}-bare.svg", "w").write(svg(fn(INK, LIVE), bg=PAPER))
