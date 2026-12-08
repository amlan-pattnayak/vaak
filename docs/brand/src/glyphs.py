"""Pull glyph outlines (whole, or split per contour) out of real fonts, as SVG paths placed in icon space."""
from fontTools.ttLib import TTFont
from fontTools.pens.recordingPen import RecordingPen
from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen

_cache = {}


def glyphset(path, location=None):
    key = (path, tuple(sorted((location or {}).items())))
    if key not in _cache:
        f = TTFont(path)
        _cache[key] = f.getGlyphSet(location=location) if location else f.getGlyphSet()
    return _cache[key]


def contours(path, name, location=None):
    """Return list of RecordingPen value-lists, one per contour, in font units (y up)."""
    gs = glyphset(path, location)
    rec = RecordingPen()
    gs[name].draw(rec)
    out, cur = [], []
    for op, args in rec.value:
        cur.append((op, args))
        if op in ("closePath", "endPath"):
            out.append(cur); cur = []
    if cur:
        out.append(cur)
    return out


def bounds(cont_list, gs=None):
    bp = BoundsPen(None)
    for c in cont_list:
        RecordingPen.replay if False else None
        for op, args in c:
            getattr(bp, op)(*args)
    return bp.bounds  # xmin, ymin, xmax, ymax


def to_svg(cont_list, a, b, c, d, e, f):
    """Affine (a b c d e f) applied in font units; use d<0 to flip y."""
    sp = SVGPathPen(None, ntos=lambda v: f"{v:.2f}".rstrip("0").rstrip("."))
    tp = TransformPen(sp, (a, b, c, d, e, f))
    for cont in cont_list:
        for op, args in cont:
            getattr(tp, op)(*args)
    return sp.getCommands()


def fit(cont_list, box, align="center"):
    """Scale+translate contours (y up) so their bounds fill box=(x, y, w, h) in y-down space. Returns (svg, scale, bounds)."""
    xmin, ymin, xmax, ymax = bounds(cont_list)
    bx, by, bw, bh = box
    s = min(bw / (xmax - xmin), bh / (ymax - ymin))
    w, h = (xmax - xmin) * s, (ymax - ymin) * s
    ox = bx + (bw - w) / 2
    oy = by + (bh - h) / 2
    # x' = s*(x - xmin) + ox ; y' = -s*(y - ymax) + oy
    return to_svg(cont_list, s, 0, 0, -s, ox - s * xmin, oy + s * ymax), s, (xmin, ymin, xmax, ymax)


def place(cont_list, s, ox, oy):
    """Uniform scale s; font-space origin (0,0) lands at (ox, oy) in y-down space."""
    return to_svg(cont_list, s, 0, 0, -s, ox, oy)
