# vaak brand concepts

`vaak-brand-concepts.html` is the concept board for vaak's app icon, wordmark and icon library. It covers three icon
directions, five wordmark faces, and Phosphor, Hugeicons, Tabler and Iconoir compared against Lucide.

**Adopted on 2026-12-08:** mark A (व. in Anek Devanagari), the wordmark "vaak." in Anek Latin 600, and Phosphor as
the icon library. `apps/vaak-settings/DESIGN.md` §4 records the rules: no वाक् in the wordmark, a tray dot that follows
vaak's state, and (still provisional) the dark badge behind the tray's व.

## Rebuild the board

Every mark and wordmark on the board is a real font outline. HarfBuzz shapes the Devanagari, so the matra and the
virama in वाक् land where the font puts them. Nothing is drawn freehand.

```sh
uv venv /tmp/vaak-brand-venv && VIRTUAL_ENV=/tmp/vaak-brand-venv uv pip install uharfbuzz fonttools
cd docs/brand/src && /tmp/vaak-brand-venv/bin/python -I build_board.py iconify
```

- `src/shape2svg.py`: shapes text with HarfBuzz and emits SVG paths. Its output was checked pixel-identical (odiff)
  against resvg's own shaped render of वाक्.
- `src/glyphs.py`: pulls single glyphs, or single contours, out of a font, such as the crescent and the dot of ँ.
- `src/concepts.py`, `src/round3.py`: every direction tried, including the dropped ones.
  `src/final.py`: the three finalists, each with a large and a small master.
- `src/words.py`: the wordmark options. `src/build_board.py` and `src/board.html`: the page itself.
- `src/iconify/`: glyph bodies from `api.iconify.design` for vaak's 54 icons in each library.
  `src/mapping.py` maps each Lucide name to its counterpart, and every mapped name was checked to exist.

## Export the adopted brand into the apps

```sh
cd docs/brand/src && /tmp/vaak-brand-venv/bin/python -I export_assets.py
```

`src/export_assets.py` needs `resvg` and ImageMagick 7 (`magick`) on PATH. It writes:
- `dist/`: master SVGs and PNG previews;
- the Tauri icons `apps/vaak-settings/src-tauri/icons/icon.ico` (16–256 px, 32 px first, small master up to 32 px)
  and `icon.png`;
- `apps/vaak-web/public/favicon.svg`;
- `wordmark-outline.ts` in both apps;
- `crates/vaak-hud-rune/assets/tray-32.rgba`. It prints the bindu's geometry, which must match the `DOT_*`
  constants in `make_tray_icon`. Commit the asset with `lib.rs`: `include_bytes!` fails the build without it.

## Fonts

`fonts/` holds 4.4 MB of OFL fonts from google/fonts: Anek Latin, Anek Devanagari, Rozha One, Tiro Devanagari
Sanskrit and Inter, each with its `OFL-*.txt` licence. They are only needed to rebuild the board or the assets. If they shouldn't be
committed, delete them and re-download them from `https://github.com/google/fonts/tree/main/ofl/<family>`. The board
itself needs no fonts, because every mark is an outline.
