# Window switcher

The window switcher takes over **Alt+Tab** on Windows. Hold **Alt** and press **Tab**: a glass panel opens in the
middle of the screen you are pointing at, with a live picture of every open window, most recently used first.
The window you were last in is already chosen, so a quick Alt+Tab goes straight back to it, as Windows' own does.
The panel opens and folds away as the notch does: it springs open with a little bounce, the windows fading in
as it lands, and tucks away quickly without one.

- **Tab** moves to the next window and **Shift+Tab** to the one before; the **arrow keys** move across the grid.
- **Let go of Alt**, press **Enter** or click a window to switch to it. **Esc** closes the panel without switching.
- A middle click on a window closes it.

Up to four windows share a row and up to three rows are shown. With more than twelve windows, keep pressing Tab
past the last row, or scroll, and the panel scrolls to show the rest. A minimized window shows how it looked
the last time it was in front while Breve was running, or its app's icon if it hasn't been. Windows an app keeps
hidden (fully transparent, of no size, or off every screen) are left out, as Windows' own Alt+Tab leaves them.

The switcher is a kit, on to begin with. Turn it off in the [Kit Store](kits.md#the-kit-store) to give Alt+Tab
back to Windows. If you already used Breve before the switcher came, it is off until you add it there.

## On Linux

The switcher works on Sway, Hyprland, niri, river and labwc. The desktop owns the keys there, so give Breve Alt+Tab
yourself. On Sway:

```
bindsym Alt+Tab exec breve --do switcher
bindsym Alt+Shift+Tab exec breve --do switcher back
```

On Hyprland, `bind = ALT, Tab, exec, breve --do switcher`. Any key held with another works, such as Super+Tab. From
there it is the same: Tab steps, the arrows move, letting go switches. The pictures are live on Sway 1.12 or newer,
labwc, Hyprland and COSMIC; niri and older versions show each window's app icon instead. GNOME and KDE don't let an app
see other windows, so the kit does nothing there; nor does it in an X11 session.
