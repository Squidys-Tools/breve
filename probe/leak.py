"""Opens the launcher 25 times over, five times round, and says what is kept. leak.py <before.exe> <after.exe>"""
import sys, re
src = open(__file__.replace("leak.py", "capture.py"), encoding="utf8").read().split("\nfor tag, exe in")[0]
sys.argv.append("shots"); __file__ = __file__.replace("leak.py", "capture.py"); exec(src)
for tag, exe in (("before", sys.argv[1]), ("after", sys.argv[2])):
    app = App(os.path.abspath(exe), tag, {}); me = psutil.Process(app.pid); kept = []
    for turn in range(6):
        time.sleep(2); kept.append(f"{me.memory_info().private / 1e6:.0f}")
        if turn < 5:
            for _ in range(25): app.do("launcher"); wait(lambda: titled(app.pid, "Breve launcher"), 4); time.sleep(.3); key(0x1B); wait(lambda: not titled(app.pid, "Breve launcher"), 4)
    note(f"{tag}: private MB after 0, 25, 50, 75, 100, 125 openings: {', '.join(kept)}; lens windows {len(lenses(app.pid))}"); app.stop()
print("::notice title=kept::" + "%0A".join(notes))
