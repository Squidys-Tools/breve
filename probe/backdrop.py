"""A picture over the whole screen, or a titled window of one: backdrop.py <picture> [title x y w h]"""
import sys, tkinter as tk
from PIL import Image, ImageTk
root = tk.Tk()
picture = Image.open(sys.argv[1]).convert("RGB")
if len(sys.argv) > 2:
    title, x, y, w, h = sys.argv[2], *map(int, sys.argv[3:7])
    root.title(title)
else:
    x, y, w, h = 0, 0, root.winfo_screenwidth(), root.winfo_screenheight()
    root.overrideredirect(True)
root.geometry(f"{w}x{h}+{x}+{y}")
image = ImageTk.PhotoImage(picture.resize((w, h)))
tk.Label(root, image=image, bd=0).pack()
root.mainloop()
