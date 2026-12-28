"""The tray menu's corners as they land on screen, over plain white, for two builds. corner.py <before.exe> <after.exe> <out>"""
import importlib.util, os, sys, time, subprocess as sp
import numpy as np
from PIL import Image
src = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "capture.py"), encoding="utf8").read().split("for tag, exe in (")[0]
__file__ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "capture.py"); exec(compile(src, "capture.py", "exec"))
Image.new("RGB", (1920, 1080), "white").save(HERE + r"\white.png")
def art(im): return "%0A".join("".join("#" if v < 110 else "+" if v < 200 else "." for v in row) for row in np.asarray(im.convert("L")))
for tag, exe in (("before", sys.argv[1]), ("after", sys.argv[2])):
    back = sp.Popen([sys.executable, HERE + r"\backdrop.py", HERE + r"\white.png"]); time.sleep(2)
    app = App(os.path.abspath(exe), tag, {}); mid = W_ // 2
    try:
        app.do("launcher"); time.sleep(2); key(0x1B); time.sleep(1.2); menu = None; tried = []
        for px, py in ((mid - 60, 60), (mid, 40), (mid - 100, 90), (mid - 60, 60)):
            app.do("fold"); move(mid, H_ - 200); time.sleep(.8); app.do("open", "home"); time.sleep(1.4); tried.append([(text(h), rect(h)) for h in windows(app.pid) if u.IsWindowVisible(h)])
            click(px, py, right=True); menu = wait(lambda: titled(app.pid, "Breve menu"), 3)
            if menu: break
        time.sleep(1)
        if not menu: print(f"::notice title=corner {tag}::no menu; {tried}; " + " | ".join(app.said(r"[^\n]+")[-12:]).replace("%", "%25"), flush=True); continue
        x, y, w, h = rect(menu); lit = [l for l in lenses(app.pid) if l[1]]
        # The last row, whose lit fill sits in the menu's own corner.
        move(x + w // 2, y + h - 34); time.sleep(.6); full = grab((x - 20, y - 20, w + 40, h + 40)); full.save(f"{OUT}/menu-white-{tag}.png")
        dark = np.asarray(full.convert("L")) < 110; rows, cols = np.where(dark)
        # From the notch down the picture may hold the notch too: take the bottom corners, which are clear of it.
        b = rows.max(); band = dark[b - 40:b + 1]; l, r = np.where(band.any(0))[0][[0, -1]]
        print(f"::notice title=corner {tag}::window {w}x{h} at {x},{y}; lens {lit}; dark area ends {l},{b} right {r}")
        print(f"::notice title=corner {tag} bottom left::{art(full.crop((l - 2, b - 27, l + 30, b + 3)))}")
        print(f"::notice title=corner {tag} bottom right::{art(full.crop((r - 29, b - 27, r + 3, b + 3)))}", flush=True)
    finally: app.stop(); back.kill()
