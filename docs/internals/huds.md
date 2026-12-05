# HUDs

Decisions behind [the HUDs](../user/huds.md). None of them polls.

- **breve takes the volume keys** (the *Volume HUD* setting): a low-level keyboard hook on a thread of its own
  swallows VolumeUp, VolumeDown and Mute, so Windows never shows its own volume flyout, and hands them to a thread
  that steps the default output device by its own step (`IAudioEndpointVolume`), as Windows does; up and down
  unmute. Every other key passes straight through. Switched off, the keys are Windows' again, and the hook is
  removed unless the lock HUD still wants it. Windows' flyout can't be hidden any other way: it is the shell's,
  not an app's.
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
