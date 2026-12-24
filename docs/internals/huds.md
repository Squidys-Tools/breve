# HUDs

Decisions behind [the HUDs](../user/huds.md). None of them polls.

- **breve takes the volume keys** (the *Volume HUD* setting): a low-level keyboard hook on a thread of its own
  swallows VolumeUp, VolumeDown and Mute, so Windows never shows its own volume flyout, and hands them to a thread
  that steps the default output device by its own step (`IAudioEndpointVolume`), as Windows does; up and down
  unmute. Every other key passes straight through. Switched off, the keys are Windows' again, and the hook is
  removed unless the lock HUD still wants it. Windows' flyout can't be hidden any other way: it is the shell's,
  not an app's.
- **The sound switcher asks an undocumented object.** Windows documents how to list the outputs and hear them change
  (`IMMDeviceEnumerator`, `IMMNotificationClient`), not how to make another the default. `win32/outputs.rs` calls
  `IPolicyConfig::SetDefaultEndpoint`, as every switcher does and Windows' own sound settings do; it has not changed
  since Windows 7. If it is ever refused, *Sound* in Windows' settings opens instead. All three roles move together,
  calls included: the list has one tick, and a call left behind on the speakers would be a surprise.
- **Letting go of the keys picks.** A hotkey says only when it was pressed, so while its list is open breve looks every
  30 ms whether its modifiers are still down, and stops with it. Nothing on Wayland can say, so there a pause of
  750 ms picks; so does the command, which no key is held for.
- **The volume's drop stays while the cursor is on it**, unlike other HUDs, since it can be clicked. With a single
  output it can't, and goes on time; nor can the pill over the open notch.
- **A pick leaves the list where it is**, for 3 s after a click and 1.5 s after the shortcut, with the volume's own line
  above it. A line of its own that named the output in place of the list read as a broken volume bar.
- **A HUD drops at its full width.** Springing out from the peek's 200 px, the window showed past its sides on Windows
  for a few frames, most with the tall list the shortcut opens.
- **Caps Lock and Num Lock** go through the same hook (`win32/keys.rs`), which is in while the *Volume HUD* or the
  *Caps Lock HUD* setting wants it; only the volume keys are ever swallowed. The hook runs before Windows applies
  the key, so the HUD shows the lock's state read there, inverted, on the first key-down; reading it on the UI
  thread after the event crosses would race Windows applying it. A held key repeats its key-down, so only the
  first after a key-up counts (`model::hud::LockWatch`).
- **Brightness** comes from WMI's `WmiMonitorBrightnessEvent`, which the display driver raises on each change;
  a thread blocks on it. Windows' own brightness flyout still shows: the keys are the laptop's firmware's.
- **Battery** changes arrive as power-setting callbacks (`PowerSettingRegisterNotification`). A machine without
  a battery registers nothing. Energy Saver (`GUID_ENERGY_SAVER_STATUS`, 24H2 on, not in the `windows` crate) and
  the older Battery Saver (`GUID_POWER_SAVING_STATUS`) are both registered, so Battery Saver stands in wherever
  Energy Saver fails to register or never reports; once Energy Saver has reported, Battery Saver is ignored.
  Each registration reports once at once, which is only a baseline.
