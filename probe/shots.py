"""Prints pictures of one build's footers, keys and buttons, as base64 PNGs: shots.py <breve.exe> <tag>"""
import base64, ctypes as C, ctypes.wintypes as W, io, json, os, subprocess as sp, sys, tempfile, time, winreg
import mss
from PIL import Image

u = C.windll.user32; C.windll.shcore.SetProcessDpiAwareness(2)
W_, H_ = u.GetSystemMetrics(0), u.GetSystemMetrics(1)
exe, tag = sys.argv[1:3]
sct = mss.mss()
def move(x, y): u.mouse_event(0x8001, int(x * 65535 / (W_ - 1)), int(y * 65535 / (H_ - 1)), 0, 0); time.sleep(.5)
def down(): u.mouse_event(2, 0, 0, 0, 0); time.sleep(.3)
def up(): u.mouse_event(4, 0, 0, 0, 0); time.sleep(.3)
def click(x, y): move(x, y); down(); up()
def chord(*vks):
    for vk in vks: u.keybd_event(vk, 0, 0, 0); time.sleep(.04)
    for vk in reversed(vks): u.keybd_event(vk, 0, 2, 0); time.sleep(.04)
def shot(name, x, y, w, h):
    s = sct.grab({"left": int(x), "top": int(y), "width": int(w), "height": int(h)}); b = io.BytesIO()
    Image.frombytes("RGB", s.size, s.rgb).save(b, "PNG", optimize=True); text = base64.b64encode(b.getvalue()).decode()
    print(f"PICTURE {tag}-{name}", flush=True)
    for i in range(0, len(text), 4000): print("DATA " + text[i:i + 4000])
    print("END", flush=True)

d = tempfile.mkdtemp(); os.makedirs(d + r"\launcher")
json.dump([{"name": "Address", "text": "12 Example Street", "keyword": ";addr"}, {"name": "Sign off", "text": "Thanks,\nSam", "keyword": ";thx"}], open(d + r"\snippets.json", "w"))
k = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\breve"); winreg.SetValueEx(k, "Widgets", 0, winreg.REG_SZ, "emoji,magnify")
env = dict(os.environ, BREVE_WELCOME="0", BREVE_STATE=d + r"\shelf.txt", BREVE_CLIPBOARD=d + r"\clip", BREVE_LAUNCHER=d + r"\launcher", BREVE_SNIPPETS=d + r"\snippets.json",
           BREVE_SEED=exe)
app = sp.Popen([exe], env=env, stderr=sp.DEVNULL, stdout=sp.DEVNULL); time.sleep(6)
def do(*words, wait=2.2): move(60, H_ - 200); sp.run([exe, "--do", *words], env=env, timeout=15); time.sleep(wait)
try:
    for t in ["The boats come in at six", "https://example.com/tides", "North street 12"]:
        sp.run("clip", input=t, text=True, shell=True); time.sleep(.6)
    mid = W_ // 2; left, foot = mid - 360, 484
    do("launcher", wait=4); shot("launcher", left - 10, 0, 740, 500)
    move(left + 490, 460); shot("hover-main", left, 430, 720, 56); down(); shot("press-main", left, 430, 720, 56); move(left + 100, 700); up()
    do("fold"); do("launcher")
    move(left + 640, 460); shot("hover-actions", left, 430, 720, 56); down(); up(); time.sleep(.6); shot("actions", left + 340, 150, 385, 340)
    do("fold"); do("snippets"); shot("snippets", left, 0, 720, 490)
    do("fold"); do("emoji"); shot("emoji", left, 430, 720, 56)
    do("fold"); do("clipboard"); shot("clipboard", mid - 390, 0, 780, 510); chord(0x11, 0x4B); time.sleep(.8); shot("clipboard-actions", mid, 220, 385, 290)
    for _ in range(3): chord(0x1B); time.sleep(.5)
    do("open", "ledge", wait=3); shot("ledge", mid - 240, 0, 480, 200)
    do("open", "settings", wait=3); s = 310; shot("settings-first", mid - s - 20, 0, 660, 420)
    click(mid - s + 40, 132); time.sleep(1); shot("settings", mid - s - 20, 0, 660, 420)
finally:
    app.kill(); app.wait()
