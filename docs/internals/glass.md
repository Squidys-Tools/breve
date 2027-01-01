# Glass

The notch is a real blur of whatever is behind it, in its own shape. The shape follows the spring.

None of the glass is drawn by breve itself. It is all in [breve's GPUI](gpui-fork.md): `gpui::Glass`, over what a
window has drawn, and the crate `gpui_glass`, whose `DesktopGlass` is behind a window. Fix or change it there, where
other apps use it too. That crate has the looks (Clear and Frosted), the controls that turn to glass, the highlight
that glides and the shapes glass can take as well. breve keeps what is its own: the islands' shapes and their springs,
which look and lens the *Glass* and *Live glass* settings choose (`src/look.rs`), the tints over the glass
(`src/frame/`) and how far the notch reaches (`src/glass.rs`).

GPUI presents through DirectComposition as the window's *topmost* visual tree (GPUI 0.3 made it non-topmost, so
[breve's GPUI](gpui-fork.md) makes it topmost again). A window can carry one more,
non-topmost tree, which DWM composes underneath GPUI's; `gpui_glass` puts the glass there, clipped to a rounded
rectangle whose top corners sit above the window and are cut off with it, which gives the notch its square top. GPUI
draws the tint and rim on top. A second such pane is the page capsule under the open notch (see
[The Kits page](kit-page.md)). Either kind of glass holds while the window is inactive, which the island always is.
While the notch is open, the lens (below) takes over from the notch's pane.

- **Live (the default).** dwmapi's undocumented shared multi-window visual (ordinals 163 and 164, as VLC 4 uses
  them) is a live copy of every window on the virtual screen except the ones excluded (the island itself), updated
  by DWM. It sits in a DirectComposition target, shifted so the part behind the window lines up, under a saturation
  (1.45x, Notchy's value for Droppy's look) and a Gaussian blur of our choosing (4 logical px). The host backdrop's
  blur is fixed and heavier than Droppy's; this one lets what is behind stay recognisable. Grey Perlin grain, added
centred on zero so it lightens nothing, keeps large flat areas from banding, as on acrylic. The visual must be made for
  a window with live preview turned off, so a cloaked tool window of breve's own hosts it. Ordinal 164 lost an
  argument before build 20000, so the path is only tried where the Windows 11 host backdrop attribute is accepted. The copy
  spans every monitor, so it is clipped to the notch plus the blur's reach *before* the blur: blurring it whole cost
  a quarter of an integrated GPU whenever anything on screen moved. Clipped, the open notch over content changing at
  30 fps costs no measurable GPU over the desktop alone, as the host backdrop does.
- **Host backdrop (the fallback, `BREVE_GLASS=host`).** Windows.UI.Composition's host backdrop brush (the desktop
  behind, blurred by the system, enabled by `DWMWA_USE_HOSTBACKDROPBRUSH`) through the same saturation, a Direct2D
  colour matrix the compositor runs. Its blur can be added to but never lightened, and Windows.UI.Composition takes
  only some built-in Direct2D effects: no displacement map, so no refraction.

## One look

Every glass takes its blur, finish and density from the one `gpui_glass::Look` set for the app, which the *Glass* setting
chooses (`look::set_frosted`): the live and capsule panes, both lenses, the Linux lens, the controls and the GPUI fills
over them (notch, stash, player, menu, capsule), so they match. *Frosted* triples the blur and takes each tint a third of
the way to opaque. The page capsule's lens has a blur of its own: light when clear, since what it bends has to be made
out. A new glass is made with `look().glass()` or `look().drop()`, never `Glass::default()`, and a tint over glass goes
through `look::tint`, or it won't follow the setting. Changing it reshapes every frame, which is what sets the new blur.
One live copy can't back every pane: a DirectComposition visual sits in one place only, so each pane keeps its own and
they share the device.

## Controls: glass inside GPUI's own window

Whatever a control picks out or holds can be a small lens over what the window has already drawn: a switch's or
slider's knob and a picker's choice while they are held or move, and the highlight that glides between
Quick convert's petals. Buttons, menus and what is chosen in a list or the window switcher are plain
fills, as macOS keeps glass off what lies on glass: over an even surface there is nothing to bend, a lit rim round
every button is noise, and a lens sliding over rows bends the words being read. A button over a picture is glass
(`sheen::over_picture`): there is something to bend, and its smoke keeps a white icon readable on any. The windows' lenses can't do that: they are other windows, and only see
what is behind breve. GPUI has no way to draw with what is under an element either, so
[breve's fork](gpui-fork.md) has one: `gpui::Glass`, an element that fills its parent, and `Window::paint_glass`. Its two
renderers bend the same way, from one shader written twice, line for line.

- **It is a primitive of GPUI's scene,** so it is ordered, clipped and faded like any other, and lies over what was
  painted before it and under what comes after. Bending inward from the edge is
  [gpui-vitra](https://github.com/kannagi0303/gpui-vitra)'s idea (MIT).
- **It takes any shape:** a rounded rectangle, whose bend is as deep as its corners are round, or an `outline` of
  points, such as a petal of Quick convert's ring, where `corner_radius` is how deep it bends. The shader curves through
  the points, as straight sides between them show at the lit rim; `gpui_glass::petals::fill` has the same curve, for a
  fill under it. The face inside the bend
  is untouched, not even blurred when clear, so text and pictures under a highlight stay sharp. What is to be bent goes
  under the glass, so a highlight's fill is painted first, then the row or card, then its lens. Words it comes to rest on
  are drawn over it instead when they would reach its bend.
- **It magnifies when asked** (`magnify`), as the Magnify kit does. Only the edge bends otherwise.
- **A highlight's leading edge runs ahead of its trailing one** (`gpui_glass::glide`), so it stretches on its way and gathers
  as it lands.
- **It bends as iOS's does,** measured from recordings of iOS 27: true in the middle, turning back in at the last of
  the rim, so a slider's track runs straight through and only flares at the edge. A switch's knob covers its whole
  track, which would look like a painted tile, so it also squeezes in what is around it (`squeeze`): the track's
  edges show inside it. What lies round it has to be drawn before it.
- **It draws a little past its bounds**: a dark outline and a soft shadow, which are the shader's, since a shadow of
  GPUI's own would be drawn under the lens and show through it.
- **How the knob moves is `gpui_glass::controls::Knob`,** springs with no clock: it swells into glass as it is pressed, clearing through a
  frosted white, follows the pointer, stretches with its speed, gives a little past an end, and wobbles as it lands. Switches,
  sliders and pickers feed it. While it is held the pointer is heard from the whole window (`controls::pointer`), as a drag
  leaves a control this small at once.
- **A frame with glass is drawn strictly in order.** Without any, GPUI draws opaque rectangles first, front to back,
  and a lens would show ones that belong over it.
- **It costs a copy and a pass each time it is drawn,** and nothing at rest: a finished switch, or one held still, asks
  for no frames.
- **The window stays see-through.** The shader mixes the lens into the copy itself and replaces what was there, alpha
  and all, so over the notch's glass a knob is still clear to the desktop.
- *Clear* bends hard with next to no blur; *Frosted* blurs, bends less and takes a denser tint.

## The lens: the open notch bends what is behind it

The open notch is Droppy's glass, bent: what is behind it through a soft round bevel, blurred as much as the live
glass, with a faint colour split and a lit rim (`crates/gpui_glass/src/windows/lens/` in the fork), under the same black-to-glass fill. It is not
macOS's clear glass on purpose, as it is there to look like Droppy's. No compositor effect displaces
pixels, so this is a pixel shader of our own (HLSL, compiled at startup with `D3DCompile`), drawn with Direct3D 11
into a composition swap chain. The hidden notch and the peek keep the compositor glass; so does the stash. The
floating player has a lens of its own (below). The launcher and the clipboard palette hang from the same edge and
have the notch's lens, made as each opens. Their text sits low, where the notch's fill is lightest, so theirs stays
black further down and ends darker (`Frame::hanging`).

- **Its small text brings its own dark** (`halo::line`). The fill lets three quarters of what is behind through at the
  notch's bottom edge, so over a white window half-clear white text there had 2:1 contrast. Darkening the glass, by
  its fill or in the lens, takes the glass away wherever the window behind is bright, and glass is what the notch is
  for. So sizes and descriptions are as white as their names, set apart by their size, with a soft glow behind the
  words alone: the glass round them stays clear, and over a dark window it can't be seen. Names get none: they read
  as they are, and the glows of long ones ran together into a dark band. The glow is a box shadow of an empty box, as
  GPUI draws none behind text.

- **The page capsule is clear glass,** after iOS's floating bars, in the same shader and the same draw as the notch:
  both hang in one window, move together and read the same reading. Its face is true and smoked, darker the brighter
  it is behind so white icons read over anything; its rim turns light inward, so what is near an edge shows twice,
  the second time mirrored; and it is lit along the top and bottom only. *Frosted* is the same
  with more blur, no darker. It needs no fill or border from GPUI then.
  Without the lens it is a compositor pane with a dark fill. The window switcher's panel is the same glass, with
  blur enough that a window behind it isn't taken for one of its cards (`Blur::panel`), and so is the tray icon's menu,
  under a darker tint for its small grey text.
- **A panel can be separate petals** (`gpui_glass::Petals`), Quick convert's ring and the arranging ring, which run
  into the drop that passes them as droplets do. They are a second entry of the shader (`ps_petals`), compiled on a thread of its own once
  either is on, so neither the notch nor the first ring waits for it. Without the lens the ring is one disc of
  the compositor's glass. The drop is drawn twice, here and as GPUI's `Glass`, from the same corners.
- **A lens can draw a second pane** under its panel or petals: the capsule's box with the panel's corners. The arranging
  ring uses it for the place the window would go, held down far less than a panel, as
  nothing is read off it and it can cover the whole screen. It can't fade, so it goes as soon as the hold ends.
- **Its highlight is a drop of glass while held,** a `gpui_glass::controls::Knob` too, dragged to another page. It is two lenses, as
  neither side sees the whole: the lens here bends the desktop and the capsule's own edge, and GPUI's `Glass` over it
  bends the icons and draws the light and shade. On
  Linux the lens is a frame behind GPUI (`gpui_glass::A_FRAME_BEHIND`), which draws the drop where it was then. The
  drop is taller than the capsule, so the window keeps room under it, which takes clicks (and on Windows shows at
  all) only while there is a drop.
- **A window of its own, just under the island.** GPUI owns the island's swap chain. The lens is a topmost tool
  window placed directly under the island in z-order, and the island's compositor glass is shrunk to nothing while
  it shows, so GPUI's tint and content draw over the lens. Raising the island (every reshape does) lifts it above
  the lens's slot, so the lens is restacked under it after each move. The lens can't be layered or
  `WS_EX_TRANSPARENT`: DirectComposition content on a layered window doesn't show. Instead its window region is
  the notch's body, which the island covers, and it answers `HTTRANSPARENT`, so it never takes a click.
- **It reads the screen once, as the notch opens.** A GDI copy of the area around the notch, taken before the
  lens shows, becomes a mipmapped texture the shader samples. Nothing runs while the notch stays open, and it
  shows in screenshots and recordings. What is behind does not move while it is open.
- **Live glass** (the setting, or `BREVE_LENS=live`) follows the screen. A capture of the screen would see the
  lens and bend its own drawing, and hiding breve from captures would hide the open notch from recordings too.
  Instead a second live copy (the live glass's shared visual) of just the region behind the notch, with the island
  and the lens left out, is shown in a window parked beside every screen and captured there with
  Windows.Graphics.Capture. Windows refuses to capture a tool window, a disabled or non-activating one, or
  one a tool window owns, so the parked window is owned by a plain window that never shows, which keeps it off
  the taskbar, and sits at the bottom of the z-order. A live
  copy can be new on every composition whether or not anything behind changed, so frames may not stop on their
  own; they are capped at 30 a second, and only while the notch is open. Where the capture reports dirty regions
  (Windows 11 24H2), a frame with none is neither copied nor drawn, and after half a second of those the capture
  slows to 10 a second until one changes (`Pace`); one in five still frames is drawn anyway, in
  case a change went unreported. It needs the live glass: over the host backdrop the lens stays a snapshot.
- **Starting and stopping the capture pumps messages** on the UI thread, so GPUI can run a frame mid-call and
  call back into the lens. Every call records what it wants, and only one applies it; one made meanwhile is taken
  up when the running one ends.
- **The floating player's lens always follows the screen.** A reading goes stale as soon as a window moves, so
  the player's lens needs the live glass and is the compositor glass without it. It reads the screen once as it
  opens, then starts its capture from a task of its own: starting one takes about 40 ms and pumps messages, and a
  player pulled out of the notch must reach Windows' move loop first. It follows at the open notch's rate,
  hovered or not: glass a fifth of a second behind what moves under it looks broken. Should the capture be
  refused, the compositor glass takes the player back for good, since a kept reading goes stale. *Live glass*
  is the open notch's alone.
- **It is a child window of the player.** A child's DirectComposition content shows above its parent's
  non-topmost tree (the compositor glass) and below the topmost one (GPUI's), so it needs no z-order of its own,
  and it moves with the player in the same step, where a window of its own would trail a drag by a frame. It
  answers `HTTRANSPARENT`, which hands clicks to the player. Its reading is the player's largest size plus a
  margin all round: a move inside the margin draws the old reading shifted, and only one past it points the live
  copy elsewhere, at the same size.
- **The panels in the corner have the same lens** (`src/frame/corner.rs`: Transform, and LocalSend's two). They can be
  dragged and stay up, so theirs follows the screen too. Their text sits as low as a palette's, so they are filled as
  one. Their window is larger than they are and keeps still while they come up and leave: a window that grew from its
  bottom edge would be moved and resized each frame, and GPUI, a frame behind, would draw that edge where it was. So
  the lens and the region are given the panel's outline inside the window. Window-wide acrylic would fill all of it, so
  where that is the only glass they are filled dark instead. Hidden while its result cards are up, Transform's panel
  lets its lens go, as a capture goes on for a hidden window.
- **Its cost is paid at startup.** Creating the device and compiling the shader takes about 100 ms (70 of it the
  compile), done when the notch is made so the first open doesn't stall. The device and the shader are shared
  by both lenses. The device stays: about 24 MB more private memory and two more threads at idle, and no idle CPU.
- **A hidden lens keeps only its device and swapchain.** The reading is several megabytes and stale by the next
  opening, so hiding drops it and has the driver free what it holds for the next draw (`Gpu::rest`).

The window-wide alternative, `SetWindowCompositionAttribute` with `ACCENT_ENABLE_ACRYLICBLURBEHIND` (what
GPUI's own `WindowBackgroundAppearance::Blurred` does), blurs the **whole window rectangle** and ignores
`SetWindowRgn` on the Windows 11 build tested (26300); only DWM's fixed ~8 px corner (`DWMWCP_ROUND`) clips it.
It is kept as the last fallback, where neither compositor glass starts (before Windows 11), and as `BREVE_GLASS=acrylic`;
it can't leave the ears' corners clear, so that notch has no ears and DWM's corners.

## The lens on Linux

`crates/gpui_glass/src/linux/gpu/` is the lens without Windows: `lens.hlsl` ported line for line to WGSL (`lens.wgsl`, so the two
look the same) and drawn with wgpu on Vulkan, which GPUI's own renderer is on Linux. It knows nothing of a
window: it reads the screen into an `Image`, draws it into an image (`Gpu::render`, what the tests and
`examples/lens.rs` use) or onto a surface (`Painter`), and the platform layer owns the window.

- **One read as the notch opens, as on Windows.** `capture::read` takes the area the window reaches, which breve gives as
  it makes the glass.
  The read has to happen before the lens window shows: on Wayland a screen copy includes every layer surface,
  ours too, so a read taken with the lens up would bend its own picture. A live lens would need the compositor to
  capture without our surfaces, which only Windows offers (the shared visual); it stays a
  snapshot on Linux, and *Live glass* gives the open notch the compositor's blur instead, where there is one.
- **How the screen is read depends on the session.** X11 reads the root window (`GetImage`). Wayland uses
  `ext-image-copy-capture-v1` where offered, else `wlr-screencopy`: Sway, Hyprland, COSMIC and the other
  wlroots-style compositors. KDE's KWin has neither, but takes pictures of an area over D-Bus
  (`org.kde.KWin.ScreenShot2`), leaving breve's own windows out; before Plasma 6.8 only for an installed breve
  ([Window switcher](switcher.md)). GNOME's Mutter offers a plain client nothing (only a portal that prompts), so
  `capture::detect` says so and the glass there is a darker fill. Under XWayland the X root shows only X clients, so a
  Wayland session never falls back to it.
- **The blur is the shader's.** wgpu has no `GenerateMips`, so a small pipeline (`mips.wgsl`) downsamples the
  reading level by level; the blur's taps read from those levels exactly as on Windows.
- **The surface wants premultiplied alpha.** The lens is translucent at its rim. A surface without
  `CompositeAlphaMode::PreMultiplied` makes `Painter::new` fail, which is the cue to use the tinted fill.
- **Wayland window.** The lens is a subsurface under its window's surface (a `wl_subsurface` placed below its
  parent, with no input region), so GPUI's tint and content draw over it as the lens window does on Windows. A
  subsurface must be on its parent's connection, so `link.rs` shares GPUI's `wl_display` through
  libwayland. Like the Windows swapchain, `Painter`'s surface only grows; a viewport shows the part the window
  covers, which also makes a fractional scale work. Folding clears it with one empty frame rather than unmapping it.
- **The lens is drawn in the window's own frame, just before it** (`Shape::set`). The subsurface is synchronised, so
  what is drawn on it shows with the window's next commit, whichever that is. Drawn from the task that asks for a
  resize it could show a frame early, over the old size; drawn after the last frame of a spring it would wait
  unseen. It presents without waiting for a frame of its own (mailbox): a synchronised subsurface gets one only
  after its parent commits, which the wait would hold up for good.

## The compositor's blur on Linux

`ext-background-effect` blurs what is behind a surface in any region, live, at a strength the compositor picks: KWin
6.7, Hyprland 0.57, niri 26.04 and COSMIC have it. (So has GNOME 51, where breve is on XWayland and can't ask.) It is
the counterpart of the live glass, behind every window, with the lens over it where that shows.

- **Its region is whole rectangles, without anti-aliasing**, so `rows` keeps it inside the drawn shape:
  the last part of a pixel at a round corner goes unblurred, where a step of blur past it would show.
- **It can stop.** The compositor says whether it blurs now (KWin's effect can be turned off), which is read again
  before each use; without it a window is filled as if it never had any.
- **Where there is no such blur (Sway, labwc), the lens stands in**, for windows that stay put until they close: the
  switcher, the palettes and the menus. It has to read the screen before the window first shows, so it is given where
  the window opens as its glass is made. The stash and the floating player move and stay up, where a reading would go
  stale, so there they are only filled darker. The panels in the corner can move too, but go once their job is done:
  they read their whole display as they open, which holds wherever they are dragged until what is behind changes.

## Consequences, and the GPUI details that had to be got right

- **The window is the notch.** It is resized and re-centred every frame as the spring moves, and the
  backdrop's clip is reshaped in the same step, so nothing outside the notch draws. It is drawn stretched along
  each side by that side's speed, like liquid, and at exactly the springs' size at rest (`model::spring::stretched`).
- **The window region shapes clicks.** `SetWindowRgn` (body plus ears) makes the transparent corners
  click-through. It clips drawing too, without anti-aliasing, and GDI's round corners sit inside a true arc, so a
  region rounded like the drawn corner cuts its smooth edge into steps. Its corners are rounded 4 px less, leaving
  the edge whole; the cost is a few pixels beside each corner that take clicks. The live glass's clip also needs
  the soft border mode, or DirectComposition draws it aliased.
- **A window Windows moves takes its glass along.** Both glasses are offset by the window's origin to line up
  with what is behind, so a floating window dragged by its caption reshapes its glass at the new origin, or it
  would show the screen from where the drag began. The live glass is placed against the virtual screen, whose
  origin moves when a monitor is added, removed or rearranged, under windows that stay put; its hidden host
  window hears `WM_DISPLAYCHANGE` and sets every pane again, and moves a capturing lens's mirror back beside the
  screens, where a new monitor could otherwise show it.
- **The resize must not happen inside `render`.** `SWP_ASYNCWINDOWPOS` only defers across threads; here it is
  synchronous, so `WM_SIZE` reaches GPUI mid-draw, where its resize callback can't update the window and GPUI
  never learns the new size. The move runs in a foreground task (what GPUI's own `Window::resize` does). The
  notch is then drawn at the viewport size GPUI reports, so its edge always matches the window's, one frame
  behind the spring.
- **GPUI creates popups with window style 0**, which Windows treats as overlapped: it enforces a minimum height
  (39 px, taller than the peek) and adds a caption once the titlebar isn't "transparent". With
  `titlebar: None`, GPUI instead insets the client area by an invisible 8 px resize frame. So: pass
  `appears_transparent: false` and replace the style with a bare `WS_POPUP` right after creation.

## Proving the blur

`scripts/check-glass.ps1` proves the blur rather than eyeballing it. It puts 6 px black/white stripes behind
the open notch (`BREVE_IDLE=open`) and compares stripe contrast through its glass, below the black top, with
the contrast beside it, in five modes:

| `BREVE_GLASS` | What it is | Contrast kept |
|---|---|---|
| `clear` | transparent fill, no blur | 1.00 (control: proves the measurement) |
| `tint` | the same fill, no blur | 0.49 (what the dark fill alone does) |
| *(default)* | the lens, over the live glass | **0.21** (43% of what the tint leaves) |
| `host` | the lens, over the host backdrop | 0.21 (43%) |
| `acrylic` | window-wide acrylic, the fallback | 0.05 (10%) |

It samples the bottom of the open notch, where the fill has faded most, so with the lens it measures the lens: its blur
matches the live glass's deviation, and what is left of the stripes there is the bevel gathering them. With
`BREVE_LENS=off` the live glass keeps 0.14 (28%; the grain is part of it) and the host backdrop 0.04 (8%). The
blur is light enough to leave some of the 6 px stripes, so the check proves there is a blur, not how light it is.
The lens's blur is a Gaussian sampled on a spiral: a grid of taps lined up with the stripes and kept 60% of them.
The `tint` control matters: the fill is still about half opaque there, so it cuts stripe contrast by itself, and
without the control that would look like blur.
A first attempt used `DwmEnableBlurBehindWindow`, which does honour an explicit blur region but is a weak blur
(0.30 against the old, lighter tint's 0.45), with the stripes plainly visible through it. It was dropped.
