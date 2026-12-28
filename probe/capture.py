"""Drives two builds of breve over a bright and a dark backdrop on a live desktop, and keeps pictures of each
surface the glass changes touch, with what can be measured. capture.py <before.exe> <after.exe> <out>"""
import ctypes as C, ctypes.wintypes as W, os, subprocess as sp, sys, time, json, shutil, re, tempfile, winreg
import mss, psutil, numpy as np
from PIL import Image, ImageDraw, ImageFont
import imageio.v2 as imageio

u = C.windll.user32; C.windll.shcore.SetProcessDpiAwareness(2)
HERE = os.path.dirname(os.path.abspath(__file__)); OUT = sys.argv[3]; os.makedirs(OUT, exist_ok=True)
W_, H_ = u.GetSystemMetrics(0), u.GetSystemMetrics(1)
notes = []
def note(text): notes.append(text); print(text, flush=True)
sct = mss.mss()
def grab(box=None):
    x, y, w, h = box or (0, 0, W_, H_)
    s = sct.grab({"left": x, "top": y, "width": w, "height": h}); return Image.frombytes("RGB", s.size, s.rgb)
def move(x, y): u.mouse_event(0x8001, int(x * 65535 / (W_ - 1)), int(y * 65535 / (H_ - 1)), 0, 0)
def click(x, y, right=False):
    move(x, y); time.sleep(.2); d, p = (8, 16) if right else (2, 4)
    u.mouse_event(d, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(p, 0, 0, 0, 0)
def key(vk): u.keybd_event(vk, 0, 0, 0); time.sleep(.05); u.keybd_event(vk, 0, 2, 0)
CB = C.WINFUNCTYPE(C.c_bool, W.HWND, W.LPARAM)
def text(h): b = C.create_unicode_buffer(256); u.GetWindowTextW(h, b, 256); return b.value
def cls(h): b = C.create_unicode_buffer(256); u.GetClassNameW(h, b, 256); return b.value
def rect(h): r = W.RECT(); u.GetWindowRect(h, C.byref(r)); return r.left, r.top, r.right - r.left, r.bottom - r.top
def windows(pid):
    tops = []
    def one(h, _):
        p = W.DWORD(); u.GetWindowThreadProcessId(h, C.byref(p))
        if p.value == pid: tops.append(h)
        return True
    u.EnumWindows(CB(one), 0); return tops
def lenses(pid):
    """(top-level or child, visible, rect) of each lens window."""
    found = []
    for top in windows(pid):
        if cls(top) == "gpui glass lens": found.append(("top", bool(u.IsWindowVisible(top)), rect(top)))
        def child(h, _):
            if cls(h) == "gpui glass lens": found.append(("child of " + (text(top) or "?"), bool(u.IsWindowVisible(h)), rect(h)))
            return True
        u.EnumChildWindows(top, CB(child), 0)
    return found
def titled(pid, title): return next((h for h in windows(pid) if text(h) == title and u.IsWindowVisible(h)), None)
def wait(cond, s=8):
    end = time.time() + s
    while time.time() < end:
        got = cond()
        if got: return got
        time.sleep(.03)
def film(path, box, seconds):
    """Frames as fast as the screen can be read, written at the pace they came."""
    frames, times, end = [], [], time.perf_counter() + seconds
    while time.perf_counter() < end: times.append(time.perf_counter()); frames.append(grab(box))
    if len(frames) < 3: return frames
    fps = 60; at = np.arange(times[0], times[-1], 1 / fps); pick = np.searchsorted(times, at, "right") - 1
    with imageio.get_writer(path, fps=fps, macro_block_size=2, quality=9) as w:
        for i in pick: w.append_data(np.asarray(frames[i]))
    return frames

class App:
    def __init__(self, exe, tag, env):
        self.exe, self.tag = exe, tag; self.dir = tempfile.mkdtemp(); self.log = os.path.join(self.dir, "log.txt")
        k = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\breve"); winreg.SetValueEx(k, "Widgets", 0, winreg.REG_SZ, "camera,switcher")
        e = dict(os.environ, BREVE_LOG="1", BREVE_WELCOME="0", BREVE_STATE=self.dir + r"\shelf.txt", BREVE_CLIPBOARD=self.dir + r"\clip",
                 BREVE_LAUNCHER=self.dir + r"\launcher", BREVE_FAKE_CAMERA=HERE + r"\day.png", **env)
        self.p = sp.Popen([exe], env=e, stderr=open(self.log, "wb"), stdout=sp.DEVNULL); self.pid = self.p.pid; self.env = e; time.sleep(5)
    def do(self, *words): return sp.run([self.exe, "--do", *words], env=self.env, timeout=15).returncode
    def said(self, pattern): return re.findall(pattern, open(self.log, encoding="utf8", errors="replace").read())
    def stop(self): self.p.kill(); self.p.wait()

def palette(app, words, title, name, bg, box):
    app.do("fold"); move(W_ // 2, H_ - 200); time.sleep(.6)
    app.do(*words); seen = wait(lambda: titled(app.pid, title)); time.sleep(1.6)
    lit = [l for l in lenses(app.pid) if l[1]]
    note(f"{app.tag}/{bg} {name}: open={bool(seen)} foreground='{text(u.GetForegroundWindow())}' lenses up={lit}")
    grab(box).save(f"{OUT}/{name}-{bg}-{app.tag}.png")
    time.sleep(1.5); note(f"{app.tag}/{bg} {name}: still open after 3 s={bool(titled(app.pid, title))}")

def run(exe, tag, bg):
    back = sp.Popen([sys.executable, HERE + r"\backdrop.py", f"{HERE}\\{bg}.png"]); time.sleep(2)
    app = App(exe, tag, {"BREVE_TRANSFORM": f"{HERE}\\day.jpg;{HERE}\\night.jpg"}); mid = W_ // 2
    try:
        # Transform's cards.
        panel = wait(lambda: titled(app.pid, "Transform"))
        if panel:
            x, y, w, h = rect(panel); click(x + w // 2, y + h - 32); wait(lambda: app.said("transform done"), 40); time.sleep(1)
            cards = titled(app.pid, "Transform results")
            if cards: x, y, w, h = rect(cards); grab((x - 10, max(y - 10, 0), w + 20, min(h + 20, H_ - max(y - 10, 0)))).save(f"{OUT}/cards-{bg}-{tag}.png")
            note(f"{tag}/{bg} cards: shown={bool(cards)}")
        for t in ["The boats come in at six", "https://example.com/tides", "const HERRING: u32 = 40;", "Call the bakery about Friday", "North street 12"]:
            sp.run(["clip"], input=t.encode(), check=True); time.sleep(.5)
        palette(app, ["launcher"], "Breve launcher", "launcher", bg, (mid - 420, 0, 840, 530))
        if bg == "bright":
            film_box = (mid - 420, 0, 840, 530)
            import threading
            threading.Thread(target=lambda: [(key(0x28), time.sleep(.16)) for _ in range(5)] + [(key(0x26), time.sleep(.16)) for _ in range(4)]).start()
            film(f"{OUT}/launcher-rows-{tag}.mp4", film_box, 2.2)
        key(0x1B); time.sleep(1.2); note(f"{tag}/{bg} launcher closed with Escape: lens windows left={lenses(app.pid)}")
        grab((mid - 420, 0, 840, 530)).save(f"{OUT}/after-close-{bg}-{tag}.png")
        # Closed by another window taking the focus: at once, with no fold.
        app.do("launcher"); wait(lambda: titled(app.pid, "Breve launcher")); time.sleep(1.4)
        click(60, H_ // 2); time.sleep(.8)
        note(f"{tag}/{bg} launcher closed by a click elsewhere: open={bool(titled(app.pid, 'Breve launcher'))} lens windows left={lenses(app.pid)}")
        grab((mid - 420, 0, 840, 530)).save(f"{OUT}/after-click-away-{bg}-{tag}.png")
        palette(app, ["clipboard"], "Breve clipboard", "clipboard", bg, (mid - 460, 0, 920, 560)); key(0x1B); time.sleep(1)
        # The camera's close button.
        app.do("camera"); time.sleep(2); grab((mid - 300, 0, 600, 360)).save(f"{OUT}/camera-{bg}-{tag}.png"); app.do("camera"); app.do("fold"); time.sleep(1.2)
        # The menu, from the notch.
        app.do("open", "home"); time.sleep(1.2); click(mid - 60, 60, right=True)
        menu = wait(lambda: titled(app.pid, "Breve menu"), 4); time.sleep(.8)
        if menu:
            x, y, w, h = rect(menu); move(x + 150, y + 110); time.sleep(.4)
            note(f"{tag}/{bg} menu: lenses up={[l for l in lenses(app.pid) if l[1]]}")
            grab((max(x - 60, 0), max(y - 20, 0), w + 120, h + 50)).save(f"{OUT}/menu-{bg}-{tag}.png"); key(0x1B); time.sleep(.6)
        note(f"{tag}/{bg} menu: shown={bool(menu)}")
        app.do("fold"); move(mid, H_ - 200); time.sleep(1)
        # The switcher, over windows of its own.
        pics = [("Harbour photos", "day.jpg"), ("Night sky", "night.jpg"), ("Harbour Weekly", "bright.png"), ("tides.rs", "dark.png")]
        wins = [sp.Popen([sys.executable, HERE + r"\backdrop.py", f"{HERE}\\{p}", t, str(60 + i * 90), str(80 + i * 60), "760", "500"]) for i, (t, p) in enumerate(pics)]
        time.sleep(2.5); app.do("switcher"); seen, t0 = [], time.perf_counter()
        while time.perf_counter() - t0 < 1.4:
            seen.append(int(any(l[1] for l in lenses(app.pid) if "switcher" in l[0]))); time.sleep(.004)
        flips = sum(a != b for a, b in zip(seen, seen[1:]))
        note(f"{tag}/{bg} switcher: lens shown at rest={bool(seen and seen[-1])} turned on or off {flips} times in {len(seen)} looks while opening")
        s = titled(app.pid, "Breve switcher")
        if s:
            x, y, w, h = rect(s); box = (max(x - 20, 0), max(y - 20, 0), min(w + 40, W_), min(h + 40, H_)); grab(box).save(f"{OUT}/switcher-{bg}-{tag}.png")
            if bg == "bright":
                box = (box[0], box[1], box[2] // 2 * 2, box[3] // 2 * 2)
                threading.Thread(target=lambda: [(app.do("switcher"), time.sleep(.25)) for _ in range(5)]).start(); film(f"{OUT}/switcher-highlight-{tag}.mp4", box, 3)
        key(0x1B); time.sleep(.8)
        for w in wins: w.kill()
        if bg == "dark":
            # What opening costs, and what is left behind.
            me = psutil.Process(app.pid); before = (me.memory_info().private / 1e6, me.num_threads(), u.GetGuiResources(int(me._handle) if hasattr(me, "_handle") else 0, 1), len(windows(app.pid)))
            n = len(app.said("launcher first render"))
            for _ in range(20): app.do("launcher"); wait(lambda: titled(app.pid, "Breve launcher"), 4); time.sleep(.45); key(0x1B); wait(lambda: not titled(app.pid, "Breve launcher"), 4)
            time.sleep(1.5); after = (me.memory_info().private / 1e6, me.num_threads(), 0, len(windows(app.pid)))
            ms = [float(v) if unit == "ms" else float(v) * 1000 for v, unit in app.said(r"launcher first render ([\d.]+)(ms|s)")][n:]
            if ms: note(f"{tag} launcher first render over {len(ms)} openings: median {np.median(ms):.1f} ms, worst {max(ms):.1f} ms")
            note(f"{tag} 20 openings: private memory {before[0]:.0f} to {after[0]:.0f} MB, threads {before[1]} to {after[1]}, top-level windows {before[3]} to {after[3]}, lens windows {len(lenses(app.pid))}")
            move(60, H_ // 2); time.sleep(6)
            for part in range(3): c0 = sum(me.cpu_times()[:2]); time.sleep(5); note(f"{tag} idle, 5 s number {part + 1}: {(sum(me.cpu_times()[:2]) - c0) / 5 * 100:.2f}% of one core")
        for line in app.said(r"[^\n]*(?:lens|glass)[^\n]*")[:6]: note(f"{tag}/{bg} log: {line.strip()}")
    finally:
        app.stop(); back.kill()
        shutil.copy(app.log, f"{OUT}/log-{bg}-{tag}.txt")

for tag, exe in (("before", sys.argv[1]), ("after", sys.argv[2])):
    for bg in ("bright", "dark"):
        try: run(os.path.abspath(exe), tag, bg)
        except Exception as e: note(f"{tag}/{bg} stopped: {type(e).__name__} {e}")
font = ImageFont.truetype("segoeui.ttf", 18)
for name in ("launcher", "clipboard", "cards", "camera", "menu", "switcher"):
    for bg in ("bright", "dark"):
        two = [f"{OUT}/{name}-{bg}-{t}.png" for t in ("before", "after")]
        if not all(map(os.path.exists, two)): continue
        a, b = map(Image.open, two); im = Image.new("RGB", (a.width + b.width + 12, max(a.height, b.height) + 34), "white"); d = ImageDraw.Draw(im)
        im.paste(a, (0, 34)); im.paste(b, (a.width + 12, 34)); d.text((8, 5), "Before (main)", "black", font); d.text((a.width + 20, 5), "After (this PR)", "black", font); im.save(f"{OUT}/compare-{name}-{bg}.png")
        diff = np.abs(np.asarray(a.resize(b.size), int) - np.asarray(b, int)).mean(); note(f"{name}/{bg}: mean difference {diff:.2f} of 255")
open(f"{OUT}/notes.txt", "w", encoding="utf8").write("\n".join(notes))
for i in range(0, len(notes), 6): print("::notice title=glass " + str(i // 6 + 1).zfill(2) + "::" + "%0A".join(n.replace("%", "%25") for n in notes[i:i + 6]), flush=True)
