"""Shape text with HarfBuzz and emit it as SVG outline paths (no font needed at render time).

usage: shape2svg.py FONT TEXT [--var wght=600,wdth=100] [--size 100] [--track 0] [--json]
Prints an SVG <path d> string in a y-down coordinate space with the baseline at y=0, plus advance width.
"""
import argparse, json, sys
import uharfbuzz as hb


class SvgPen:
    def __init__(self, ox, scale):
        self.d, self.ox, self.s = [], ox, scale

    def _p(self, x, y):
        return f"{(self.ox + x) * self.s:.2f} {-y * self.s:.2f}"

    def move_to(self, x, y): self.d.append("M" + self._p(x, y))
    def line_to(self, x, y): self.d.append("L" + self._p(x, y))
    def quadratic_to(self, x1, y1, x, y): self.d.append("Q" + self._p(x1, y1) + " " + self._p(x, y))
    def cubic_to(self, x1, y1, x2, y2, x, y):
        self.d.append("C" + self._p(x1, y1) + " " + self._p(x2, y2) + " " + self._p(x, y))
    def close_path(self): self.d.append("Z")


def shape(font_path, text, variations=None, size=100.0, track=0.0, features=None):
    blob = hb.Blob.from_file_path(font_path)
    face = hb.Face(blob)
    font = hb.Font(face)
    if variations:
        font.set_variations(variations)
    upem = face.upem
    scale = size / upem
    buf = hb.Buffer()
    buf.add_str(text)
    buf.guess_segment_properties()
    hb.shape(font, buf, features or {})
    x = 0.0
    parts, glyphs = [], []
    funcs = hb.DrawFuncs()
    for info, pos in zip(buf.glyph_infos, buf.glyph_positions):
        pen = SvgPen(x + pos.x_offset, scale)
        # y offsets: shift by drawing then translating is simpler via transform; offsets are rare here
        funcs.set_move_to_func(lambda x_, y_, st, p=pen, yo=pos.y_offset: p.move_to(x_, y_ + yo))
        funcs.set_line_to_func(lambda x_, y_, st, p=pen, yo=pos.y_offset: p.line_to(x_, y_ + yo))
        funcs.set_quadratic_to_func(lambda a, b, c, d, st, p=pen, yo=pos.y_offset: p.quadratic_to(a, b + yo, c, d + yo))
        funcs.set_cubic_to_func(lambda a, b, c, d, e, f, st, p=pen, yo=pos.y_offset: p.cubic_to(a, b + yo, c, d + yo, e, f + yo))
        funcs.set_close_path_func(lambda st, p=pen: p.close_path())
        funcs.draw_glyph(font, info.codepoint, None)
        parts.append(" ".join(pen.d))
        glyphs.append({"gid": info.codepoint, "name": font.get_glyph_name(info.codepoint), "x": x * scale,
                       "adv": pos.x_advance * scale, "d": " ".join(pen.d)})
        x += pos.x_advance + track * upem / 1000
    ext = font.get_font_extents("ltr")
    return {"d": " ".join(parts), "width": (x - track * upem / 1000) * scale, "glyphs": glyphs,
            "ascender": ext.ascender * scale, "descender": ext.descender * scale}


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("font"); ap.add_argument("text")
    ap.add_argument("--var", default="")
    ap.add_argument("--size", type=float, default=100)
    ap.add_argument("--track", type=float, default=0, help="extra space per glyph, in 1/1000 em")
    ap.add_argument("--json", action="store_true")
    a = ap.parse_args()
    var = {k: float(v) for k, v in (kv.split("=") for kv in a.var.split(",") if kv)}
    r = shape(a.font, a.text, var, a.size, a.track)
    if a.json:
        json.dump(r, sys.stdout)
    else:
        print(r["d"]); print("width", r["width"], file=sys.stderr)
