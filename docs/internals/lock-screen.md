# Lock screen

`breve --lock` (`src/lock/`) is a screen locker, not an overlay. Droppy draws its lock screen windows above
macOS's own; Wayland has no such level. While a session is locked (`ext-session-lock-v1`) the compositor shows
only the locking client's surfaces, so breve can have a lock screen only by being the locker. GNOME's Mutter and
KDE's KWin don't implement the protocol; their lock screens are the shell's, and breve can't reach them.

- **A process of its own.** `--lock` never starts GPUI. It shares the exe and reuses the media session
  (`now_playing::session`) and the model's rules, but it runs only while locked, on its own Wayland connection,
  and draws with tiny-skia and cosmic-text into shared memory. It costs nothing unlocked, and a bug in the island
  can't open a lock.
- **Locking comes first.** The lock is requested before shared memory, fonts or the media thread. Each screen
  gets a plain dark frame the moment it is configured (that is what makes the compositor say *locked*); the
  picture follows once fonts are found. A screen plugged in while locked is covered the same way.
- **Failing safe is the protocol's job, not breve's.** If the process dies the compositor keeps the session
  locked (Sway shows red). Every error path after locking exits without unlocking. The only unlock is a
  `verdict(true)` from PAM, followed by a round trip so the compositor has it before the process ends.
- **PAM through `nonstick`.** A safe binding (MIT, `libpam-sys` without bindgen; the `pam` crate needs libclang
  at build time). The service is `breve-lock` if the system has one, else `login`, as xsecurelock does. The
  password is checked on a thread of its own, because a wrong one makes PAM wait on purpose; typing is ignored
  meanwhile. The user is looked up by uid (`getpwuid_r`), not from the environment.
- **The prompt's rules are in `model::lock`** (typing, the refusal, the lockout after three failures, the idle
  put-away) and the layout in `model::lock_layout`, with tests; the process only feeds them keys and draws.
- **The sans-serif is asked of fontconfig.** cosmic-text's own `sans-serif` resolves through a family that is
  usually missing and then matches by weight alone, which on a stock desktop picked an emoji font for weights
  200 and 500. `fc-match sans-serif` names the real one.
- **It wakes only when something changes:** a track event, a key, the minute, and each second while the card is
  playing (the progress). The static backdrop is kept between frames.
- **A screen is two layers.** The picture behind (cover, gradient, photo, or a video's latest frame) and the words
  and card over it on a transparent pixmap, which changes by the minute or the second. They meet once, in the
  shared-memory buffer, and only along the rows where the top layer has something; blending a full-screen layer
  per frame cost more than the video's decoding. The veil that keeps white text readable is part of the picture
  behind: baked once for a still, and applied by FFmpeg for a video.
- **Video is FFmpeg's.** One process a screen, looped, rawvideo frames over a pipe at 15 a second and no larger
  than 1920 wide (a larger screen enlarges them). `-re` is what holds it to real time: without it FFmpeg decodes
  as fast as the pipe drains and the screen burns a core. Closing the pipe ends it, so a locker that exits leaves
  nothing running. The locker never downloads anything: `--lock-background video` fetches FFmpeg beforehand, and
  a locker without it shows the cover rather than wait on a network that a locked machine may not have.
- **The choice is saved as one string** (`LockBackground`: `cover`, or `gradient:`, `photo:`, `video:` and an
  absolute path), parsed in `model::lock_background` with the palette picking and the corner mesh.
  A gradient is the four colours that stand for the photo (common, well apart, vivid counting more than grey),
  laid on the corners lightest to darkest and blended smoothly.
- **What starts it.** The tray line and `--do lock` spawn `breve --lock` as a child, reaped by a thread. The
  system's request is logind's `Lock` signal on this session (found with `GetSessionByPID`), heard on a thread
  that blocks on the system bus. It is opt-in (`LockOnRequest`), because an idle daemon that already runs another
  locker on that signal would race it. Switching it off only stops answering; a thread blocked on a signal costs
  nothing and the bus can't be unsubscribed from cleanly.
