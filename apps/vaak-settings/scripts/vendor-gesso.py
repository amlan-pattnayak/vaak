#!/usr/bin/env python3
"""Copy Gesso components and tokens into this app (shadcn-style: they become vaak's own code).

Usage: python3 scripts/vendor-gesso.py [path-to-gesso]
Reads the built registry (apps/docs/public/r/*.json) and the token build (packages/tokens/dist),
writes src/components/ui/*, src/lib/utils.ts, styles/gesso*.css and records the Gesso commit in
styles/GESSO_SOURCE. Nothing here links to the Gesso folder at build time.
"""
import json, pathlib, subprocess, sys

APP = pathlib.Path(__file__).resolve().parents[1]
GESSO = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else APP.parents[3] / "gesso").resolve()
REG = GESSO / "apps/docs/public/r"
ITEMS = ["base", "button", "switch", "field", "scroll-area", "select", "toggle", "toggle-group",
         "tooltip", "meter", "kbd", "badge", "input", "alert-dialog", "radio-group", "theme-jacaranda"]

seen, queue = set(), list(ITEMS)
while queue:
    name = queue.pop(0)
    if name in seen:
        continue
    seen.add(name)
    item = json.loads((REG / f"{name}.json").read_text())
    for dep in item.get("registryDependencies") or []:
        queue.append(dep.removeprefix("@gesso/"))
    for f in item.get("files", []):
        src, target = f["path"], f.get("target")
        if target and target.startswith("~/styles/"):
            out = APP / "styles" / target.removeprefix("~/styles/")
        elif src.startswith("src/ui/"):
            out = APP / "src/components/ui" / src.removeprefix("src/ui/")
        elif src.startswith("src/lib/"):
            out = APP / "src/lib" / src.removeprefix("src/lib/")
        else:
            print("skip", name, src); continue
        out.parent.mkdir(parents=True, exist_ok=True)
        text = f["content"]
        if out.name == "gesso.css":  # point the bridge at the vendored token file, not the package
            text = text.replace('@import "@gesso/tokens/tailwind.css";', '@import "./gesso-tokens.css";\n@import "./gesso-alias.css";')
        out.write_text(text)
        print("wrote", out.relative_to(APP))

tw = (GESSO / "packages/tokens/dist/tailwind.css").read_text()
(APP / "styles/gesso-tokens.css").write_text(tw)
# the shadcn colour names (--background, --border…) the bridge reads, mapped to --gesso-* values
(APP / "styles/gesso-alias.css").write_text((GESSO / "packages/tokens/dist/shadcn-alias.css").read_text())
commit = subprocess.run(["git", "-C", str(GESSO), "log", "-1", "--format=%h %ad %s", "--date=short"],
                        capture_output=True, text=True).stdout.strip()
(APP / "styles/GESSO_SOURCE").write_text(f"Gesso {commit}\nItems: {', '.join(sorted(seen))}\n")
print("gesso", commit, "items", len(seen))
