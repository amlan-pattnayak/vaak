import json, sys
def names(p):
    j = json.load(open(f"{p}.json"))
    n = set(j.get("uncategorized", []))
    for v in j.get("categories", {}).values(): n |= set(v)
    n |= set(j.get("hidden", [])); n |= set(j.get("aliases", {}).keys())
    return n
KW = {
 "AppWindow":["app-window","browser","window"], "ArrowRight":["arrow-right"], "AudioLines":["audio","waveform","wave","sound"],
 "BookA":["book","dictionary","vocab"], "Check":["check"], "ChevronDown":["chevron-down","caret-down","nav-arrow-down","arrow-down-01"],
 "ChevronRight":["chevron-right","caret-right","nav-arrow-right","arrow-right-01"], "Circle":["circle"], "CircleX":["circle-x","x-circle","xmark-circle","cancel-circle"],
 "ClipboardX":["clipboard"], "Copy":["copy"], "CornerDownLeft":["corner-down-left","elbow-down-left","arrow-left-down","enter","return"],
 "Cpu":["cpu","chip"], "Download":["download"], "FolderOpen":["folder-open","folder"], "Gauge":["gauge","speed","dashboard-speed"],
 "Globe":["globe","world"], "History":["history","clock-counter","clock-rotate"], "House":["house","home"], "Info":["info"],
 "KeyRound":["key"], "Keyboard":["keyboard"], "Languages":["language","translat"], "Loader2":["loader","spinner","loading","circle-notch"],
 "Lock":["lock"], "MessageSquare":["message","chat"], "Mic":["mic"], "Minus":["minus"], "Monitor":["monitor","desktop","computer"],
 "Moon":["moon"], "Palette":["palette","paint"], "PanelLeftClose":["sidebar","panel","layout-sidebar"], "PanelLeftOpen":["sidebar","panel-left"],
 "Play":["play"], "Plus":["plus","add"], "Power":["power"], "Repeat":["repeat"], "RotateCw":["rotate","clockwise","refresh","reload"],
 "Scissors":["scissor","cut"], "Search":["search","magnifying"], "ShieldAlert":["shield"], "ShieldCheck":["shield"],
 "SlidersHorizontal":["slider","adjustments","settings"], "Sparkles":["sparkl","spark","magic"], "SquarePen":["pen","edit","note"],
 "SquareTerminal":["terminal","command-line","console"], "Stethoscope":["stethoscope","doctor","health"], "Sun":["sun"], "Timer":["timer","stopwatch"],
 "TriangleAlert":["warning","alert-triangle","triangle"], "Undo2":["undo","arrow-back","u-up-left"], "Volume2":["volume","speaker","sound-high"],
 "WandSparkles":["wand","magic"], "X":["x","xmark","cancel"],
}
p = sys.argv[1]; N = names(p)
for k, kws in KW.items():
    hits = sorted({n for n in N for w in kws if w in n and not n.endswith(("-fill","-bold","-thin","-light","-duotone","-solid","-filled","-sharp","-twotone","-bulk","-off","-slash"))}, key=len)[:14]
    print(f"{k}: {' '.join(hits)}")
