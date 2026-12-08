"""Build docs/brand/vaak-brand-concepts.html: the icon, wordmark and icon-library concept board.

Run from this folder with a Python that has uharfbuzz + fonttools:
    python build_board.py ICONIFY_DIR
ICONIFY_DIR holds body-{lucide,ph,tabler,hugeicons}.json and pb.json fetched from api.iconify.design (see README).
Every mark and wordmark is emitted as outline paths, so the page needs no brand fonts to render them.
"""
import json, os, re, sys, warnings
warnings.simplefilter("ignore")
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from concepts import INK, PAPER, LIVE, FONTS, ankur, nada
from final import FINALISTS
from round3 import mic, hybrid
from shape2svg import shape
from mapping import M

ICONIFY = sys.argv[1]
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "vaak-brand-concepts.html")
ANEKL, ANEKD = FONTS + "AnekLatin[wdth,wght].ttf", FONTS + "AnekDevanagari[wdth,wght].ttf"
INTER, ROZHA, TIRO = FONTS + "Inter[opsz,wght].ttf", FONTS + "RozhaOne-Regular.ttf", FONTS + "TiroDevanagariSanskrit-Regular.ttf"
DOT = 'style="fill:var(--dot,#d9342a)"'


def themed(markup):
    """Mark drawn with fg=currentColor and the bindu as a CSS variable, so <use> can recolour both."""
    return markup.replace('fill="__DOT__"', DOT)


symbols = []


def sym(id_, body, vb="0 0 1024 1024"):
    symbols.append(f'<symbol id="{id_}" viewBox="{vb}">{body}</symbol>')


# ── marks ──────────────────────────────────────────────────────────────────────────────────────────────────────
for key, (label, big, small) in FINALISTS.items():
    for size, fn in (("L", big), ("S", small)):
        g = themed(fn("currentColor", "__DOT__"))
        sym(f"m-{key}-{size}", g)  # bare glyph
        sym(f"t-{key}-{size}", '<rect width="1024" height="1024" rx="228" style="fill:var(--tile,#16171a)"/>' + g)
for key, fn in (("ankur", ankur), ("nada", nada), ("mic", mic), ("hybrid", hybrid)):
    sym(f"t-x-{key}", '<rect width="1024" height="1024" rx="228" style="fill:var(--tile,#16171a)"/>' + themed(fn("currentColor", "__DOT__")))


def use(id_, px, cls="", style=""):
    return f'<svg class="{cls}" width="{px}" height="{px}" style="{style}" aria-hidden="true"><use href="#{id_}"/></svg>'


# ── wordmarks ──────────────────────────────────────────────────────────────────────────────────────────────────
def wordmark(font, var, track, size=100, text="vaak", dot=True):
    r = shape(font, text, var, size, track)
    rr = size * 0.075
    cx = r["width"] + rr * 1.5 + size * 0.02
    w = cx + rr + 4 if dot else r["width"] + 4
    asc = size * 0.78
    vb = f"-2 {-asc:.1f} {w:.1f} {asc + size * 0.06:.1f}"
    d = f'<path d="{r["d"]}" fill="currentColor"/>'
    if dot:
        d += f'<circle cx="{cx:.1f}" cy="{-rr:.1f}" r="{rr:.1f}" {DOT}/>'
    return vb, d, w / (asc + size * 0.06)


WORDS = [
    ("anek", "Anek Latin 600", "Ek Type, Mumbai · OFL · matched to Anek Devanagari, so वाक् and vaak are drawn by one hand",
     ANEKL, {"wght": 600, "wdth": 100}, -12),
    ("anekw", "Anek Latin 600, wide", "Same family on its width axis; calmer, more like a nameplate", ANEKL, {"wght": 600, "wdth": 118}, -6),
    ("inter", "Inter Display 650", "Today's UI face; safe, but it is everyone's wordmark", INTER, {"wght": 650, "opsz": 32}, -28),
    ("rozha", "Rozha One", "Indian Type Foundry · OFL · high-contrast display, an Indian masthead", ROZHA, {}, -6),
    ("tiro", "Tiro Devanagari Sanskrit", "Tiro Typeworks · OFL · drawn for Sanskrit scholarship; bookish", TIRO, {}, 0),
]
word_rows = []
for k, name, note, f, v, t in WORDS:
    vb, d, ratio = wordmark(f, v, t)
    sym(f"w-{k}", d, vb)
    word_rows.append((k, name, note, ratio))
deva = shape(ANEKD, "वाक्", {"wght": 500, "wdth": 100}, 100)
sym("w-deva", f'<path d="{deva["d"]}" fill="currentColor"/>', f'-2 -82 {deva["width"] + 4:.1f} 116')
deva_ratio = (deva["width"] + 4) / 116
anek_ratio = word_rows[0][3]

# Devanagari specimens for the "why" section (real font outlines)
for k, txt, f, v in (("bindu", "ं", ANEKD, {"wght": 650}), ("chandra", "ँ", ANEKD, {"wght": 650}), ("va", "व", ANEKD, {"wght": 650})):
    r = shape(f, txt, v, 100)
    sym(f"g-{k}", f'<path d="{r["d"]}" fill="currentColor"/>', "-80 -150 200 200" if k != "va" else f"-6 -82 {r['width'] + 12:.0f} 100")

# ── icon libraries ─────────────────────────────────────────────────────────────────────────────────────────────
SETS = [("lucide", "Lucide", "today"), ("ph", "Phosphor", "recommended"), ("hugeicons", "Hugeicons", "runner-up"), ("tabler", "Tabler", "too close to Lucide")]
keys = list(M)
luc_names = open(os.path.join(ICONIFY, "lists.txt")).read().split("\n")[0].split(",")
bodies = {p: json.load(open(os.path.join(ICONIFY, f"body-{p}.json"))) for p, _, _ in SETS}


def icon_name(p, i):
    return luc_names[i] if p == "lucide" else M[keys[i]][["ph", "tabler", "hugeicons"].index(p)]


for p, _, _ in SETS:
    j = bodies[p]
    for i in range(len(keys)):
        n = icon_name(p, i)
        ic = j["icons"].get(n) or j["icons"][j["aliases"][n]["parent"]]
        w = ic.get("width", j.get("width", 24)); h = ic.get("height", j.get("height", 24))
        sym(f"i-{p}-{i}", ic["body"], f"0 0 {w} {h}")
pb = json.load(open(os.path.join(ICONIFY, "pb.json")))
for n in ("app-window", "magic-wand", "app-window-bold", "magic-wand-bold"):
    sym(f"i-pb-{n}", pb["icons"][n]["body"], "0 0 256 256")

PICK = ["Mic", "AudioLines", "Keyboard", "BookA", "History", "SquareTerminal", "WandSparkles", "Sparkles",
        "ShieldCheck", "TriangleAlert", "Stethoscope", "Languages", "Cpu", "ClipboardX", "PanelLeftClose", "Loader2"]


def icon_row(p, idx, px):
    return "".join(f'<svg class="ic" width="{px}" height="{px}" aria-label="{keys[i]}"><use href="#i-{p}-{i}"/></svg>' for i in idx)


lib_spec = "".join(
    f'<div class="lib"><p class="lib-h"><b>{n}</b> <span>{tag}</span></p>'
    f'<div class="ic-row big">{icon_row(p, [keys.index(k) for k in PICK], 28)}</div>'
    f'<div class="ic-row">{icon_row(p, range(len(keys)), 18)}</div></div>'
    for p, n, tag in SETS)

# ── page pieces ────────────────────────────────────────────────────────────────────────────────────────────────


def lockup(cls, tile_px=96):
    h = tile_px * 0.42
    return (f'<div class="lockup {cls}">{use("t-akshara-anek-L", tile_px)}'
            f'<div class="lk-words"><svg height="{h:.0f}" width="{h * anek_ratio:.0f}" aria-label="vaak"><use href="#w-anek"/></svg>'
            f'<svg class="lk-deva" height="{h * 0.52:.0f}" width="{h * 0.52 * deva_ratio:.0f}" aria-label="वाक्"><use href="#w-deva"/></svg></div></div>')


def ladder(key, ground):
    tiles = "".join(f'<figure>{use("t-%s-%s" % (key, "S" if s <= 32 else "L"), s)}<figcaption>{s}</figcaption></figure>' for s in (16, 24, 32, 48, 64))
    tray = "".join(
        f'<figure>{use(f"m-{key}-S", s, "tray", f"--dot:{c}")}<figcaption>{s} · {lab}</figcaption></figure>'
        for s, c, lab in ((16, "#8a8c93", "warming"), (16, "#3ccb6b", "ready"), (16, LIVE, "live"), (24, LIVE, "live"), (32, LIVE, "live")))
    return f'<div class="ladder {ground}"><div class="lad-set">{tiles}</div><div class="lad-set">{tray}</div></div>'


DIRS = [
    ("akshara-anek", "A · व. in Anek Devanagari", "Recommended",
     "The letter va from Ek Type's Anek, a monolinear Indian design that sits beside Inter, followed by the bindu. "
     "Every stroke stays a whole pixel at 16 px, so it reads as व. even in the tray. To a Hindi reader, व. may read as an abbreviation of वाक् (see above)."),
    ("akshara-rozha", "B · व. in Rozha One", "Editorial",
     "The same idea in Indian Type Foundry's high-contrast display face: an Indian newspaper masthead. "
     "Beautiful at 48 px and up, but its hairline headstroke turns grey at 16–24 px, so it would need A's small master anyway."),
    ("chandrabindu", "C · the chandrabindu", "Story-rich, weaker",
     "The crescent-and-dot that marks a resonating sound in Devanagari: nāda cradling the bindu. "
     "It survives at 16 px and its dot can carry state, but at most sizes it reads as an eye or a smiley before it reads as Indian."),
]
dir_cards = "".join(
    f'<article class="dir{" pick" if i == 0 else ""}"><div class="dir-art">{use(f"t-{k}-L", 168)}</div>'
    f'<h3>{t} <span class="tag">{tag}</span></h3><p>{body}</p>{ladder(k, "dark")}{ladder(k, "light")}</article>'
    for i, (k, t, tag, body) in enumerate(DIRS))

DROPPED = [("ankur", "Ankur, a sprout from the bindu", "Read as a rabbit with a red nose."),
           ("nada", "Nāda, four nested levels", "Read as a cake, or a pagoda."),
           ("mic", "Chandrabindu on a stand", "Read as a trophy cup."),
           ("hybrid", "Latin v under a headstroke", "Read as an odd serif V; the shirorekha did not carry.")]
dropped = "".join(f'<figure class="drop">{use(f"t-x-{k}", 88)}<figcaption><b>{t}</b><br>{why}</figcaption></figure>' for k, t, why in DROPPED)

words_html = "".join(
    f'<div class="wrow{" pick" if k == "anek" else ""}"><svg class="wm" height="56" width="{56 * r:.0f}" aria-label="vaak, {n}"><use href="#w-{k}"/></svg>'
    f'<div><b>{n}</b>{" <span class=tag>Recommended</span>" if k == "anek" else ""}<br><span class="muted">{note}</span></div></div>'
    for k, n, note, r in word_rows)

LIB_ROWS = [
    ("Phosphor", "@phosphor-icons/react 2.1.10", "≈1,500 × 6 weights", "53 of 54", "ClipboardX becomes clipboard-text; the sidebar toggles lose their arrow",
     "thin · light · regular · bold · fill · duotone", "MIT", "May 2025", "@phosphor-icons/core"),
    ("Hugeicons", "@hugeicons/react 1.1.10 + core-free-icons 4.4.0", "6,114 (free set)", "54 of 54 (Iconify set)", "Some odd metaphors (its keyboard reads as a robot face)",
     "stroke rounded is free (MIT); 9 more styles need a paid Pro seat", "MIT", "Oct 2026", "via its JS data or Iconify"),
    ("Tabler", "@tabler/icons-react 3.56.0", "6,898", "54 of 54", "Near-identical to Lucide at 18 px: same 2 px stroke, same metaphors",
     "outline · filled", "MIT", "Dec 2026", "@tabler/icons"),
    ("Iconoir", "iconoir-react 7.12.2", "1,671", "at most 50", "No keyboard, power, stethoscope or spinner: out",
     "regular · solid", "MIT", "Nov 2026", "yes"),
]
lib_table = "".join(f"<tr><td><b>{a}</b><br><span class=muted>{b}</span></td><td>{c}</td><td>{d}</td><td>{e}</td><td>{f}</td><td>{g}</td><td>{h}</td></tr>"
                    for a, b, c, d, e, f, g, h, _ in LIB_ROWS)

html = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "board.html")).read()
html = (html.replace("{{SYMBOLS}}", "".join(symbols))
            .replace("{{HERO_TILE}}", use("t-akshara-anek-L", 232, "hero-tile"))
            .replace("{{LOCK_LIGHT}}", lockup("on-light"))
            .replace("{{LOCK_DARK}}", lockup("on-dark"))
            .replace("{{DIRS}}", dir_cards).replace("{{DROPPED}}", dropped)
            .replace("{{WORDS}}", words_html).replace("{{LIB_TABLE}}", lib_table).replace("{{LIB_SPEC}}", lib_spec)
            .replace("{{CUR_ICON}}", '<svg width="72" height="72" viewBox="0 0 32 32" aria-label="today\'s icon"><circle cx="16" cy="16" r="14" fill="#141518"/><circle cx="16" cy="16" r="5.5" fill="#d9342a"/></svg>')
            .replace("{{NEW_ICON}}", use("t-akshara-anek-L", 72, "", "color:#fbfbfc"))
            .replace("{{G_BINDU}}", '<svg width="40" height="40" viewBox="0 0 40 40" aria-label="bindu"><circle cx="20" cy="20" r="11" fill="#d9342a"/></svg>')
            .replace("{{G_CHANDRA}}", use("m-chandrabindu-L", 76, "gly"))
            .replace("{{G_VA}}", use("m-akshara-anek-L", 76, "gly"))
            .replace("{{PILL12}}", "".join(f'<svg class="ic" width="12" height="12"><use href="#i-pb-{n}"/></svg>' for n in ("app-window", "magic-wand"))
                     + '<span class="pill-sep"></span>'
                     + "".join(f'<svg class="ic" width="12" height="12"><use href="#i-pb-{n}-bold"/></svg>' for n in ("app-window", "magic-wand"))))
assert "{{" not in html, re.findall(r"\{\{\w+\}\}", html)
open(OUT, "w").write(html)
print(OUT, len(html) // 1024, "KB", len(symbols), "symbols")
