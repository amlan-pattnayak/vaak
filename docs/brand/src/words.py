import sys, os; sys.path.insert(0, ".")
import warnings; warnings.simplefilter("ignore")
from shape2svg import shape
from concepts import INK, PAPER, LIVE, FONTS
from final import FINALISTS
ANEKL, ANEKD = FONTS + "AnekLatin[wdth,wght].ttf", FONTS + "AnekDevanagari[wdth,wght].ttf"
INTER, ROZHA, TIRO = FONTS + "Inter[opsz,wght].ttf", FONTS + "RozhaOne-Regular.ttf", FONTS + "TiroDevanagariSanskrit-Regular.ttf"

OPTS = [
  ("Anek Latin 600", ANEKL, {"wght": 600, "wdth": 100}, -12),
  ("Anek Latin 600 · wide", ANEKL, {"wght": 600, "wdth": 118}, -6),
  ("Inter Display 650", INTER, {"wght": 650, "opsz": 32}, -28),
  ("Rozha One", ROZHA, {}, -6),
  ("Tiro Devanagari Sanskrit (Latin)", TIRO, {}, 0),
]
def word(font, var, track, size, x, base, fg, dot, text="vaak"):
    r = shape(font, text, var, size, track)
    # x-height from 'x' bbox is fiddly; use 'a' glyph: dot radius = 0.085*size, sits on baseline
    rr = size * 0.075
    cx = x + r["width"] + rr * 1.5 + size * 0.02
    return (f'<path transform="translate({x} {base})" d="{r["d"]}" fill="{fg}"/>'
            f'<circle cx="{cx:.1f}" cy="{base - rr:.1f}" r="{rr:.1f}" fill="{dot}"/>'), cx + rr

rows, y = [], 0
for label, f, v, t in OPTS:
    y += 150
    g, _ = word(f, v, t, 110, 60, y, INK, LIVE)
    rows.append(g)
    rows.append(f'<path transform="translate(560 {y-92})" d="{shape(INTER, label, {"wght": 450, "opsz": 14}, 15)["d"]}" fill="#686a72"/>')
W = 900
open("words.svg", "w").write(f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{y+50}"><rect width="100%" height="100%" fill="{PAPER}"/>{"".join(rows)}</svg>')

# lockups: icon tile + vaak. + वाक् beneath, light & dark
icon = FINALISTS["akshara-anek"][1]
def lockup(bg, fg, dot, tilebg, tilefg):
    s = 140 / 1024
    tile = f'<g transform="translate(40 40) scale({s})"><rect width="1024" height="1024" rx="228" fill="{tilebg}"/>{icon(tilefg, dot)}</g>'
    g, end = word(ANEKL, {"wght": 600, "wdth": 100}, -12, 96, 212, 128, fg, dot)
    deva = shape(ANEKD, "वाक्", {"wght": 500, "wdth": 100}, 38)
    d = f'<path transform="translate(216 172)" d="{deva["d"]}" fill="{fg}" opacity="0.55"/>'
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="560" height="220"><rect width="100%" height="100%" fill="{bg}"/>{tile}{g}{d}</svg>'
open("lock-light.svg", "w").write(lockup(PAPER, INK, LIVE, INK, PAPER))
open("lock-dark.svg", "w").write(lockup("#111214", "#ecedef", LIVE, "#ecedef", INK))
