"""Where the notch is in each frame of a recording of its close: what differs from the last frame."""
import subprocess, sys, os, glob
import numpy as np
W, H = 880, 420
fps = float(sys.argv[2]) if len(sys.argv) > 2 else 30
for path in sorted(glob.glob(os.path.join(sys.argv[1], "*.mkv"))):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", path, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], capture_output=True).stdout
    a = np.frombuffer(raw, np.uint8).reshape(-1, H, W, 3).astype(np.int16)
    last = a[-1]
    print(f"== {os.path.basename(path)} frames {len(a)}")
    previous, printed = None, 0
    for i, f in enumerate(a):
        d = np.abs(f - last).max(-1) > 24
        if not d.any():
            line = "gone"
        else:
            rows = np.where(d.sum(1) > 60)[0]
            body = np.where(d.sum(1) > 185)[0]
            if not len(rows): line = "gone"
            else:
                bottom = rows[-1] + 1
                edge = body[-1] + 1 if len(body) else bottom
                cols = np.where(d[:max(edge - 24, 1)].any(0))[0] if edge > 24 else np.where(d[:edge].any(0))[0]
                band = f[max(edge - 12, 0):max(edge - 4, 1), 300:580].reshape(-1, 3).mean(0).round().astype(int)
                line = f"body {edge:3d} all {bottom:3d} x {cols[0] if len(cols) else -1:3d}-{cols[-1] if len(cols) else -1:3d} top row {int(d[0].sum()):3d} low band {tuple(int(v) for v in band)}"
        if line != previous and printed < 34:
            print(f"{i / fps * 100:6.0f} ms  {line}")
            printed += 1
        previous = line
