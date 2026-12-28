# Now Playing

Decisions behind [Now Playing](../user/now-playing.md). The player is the open notch's Home page, never empty: with no
session it shows an idle card of the same size, so the open notch doesn't jump when something starts.

- **Event-driven only.** `src/now_playing/session.rs` subscribes to `SessionsChanged`, `CurrentSessionChanged` and
  every session's `PlaybackInfoChanged` (`model::sessions` picks the one shown from them), and the shown session's
  `MediaPropertiesChanged` and `TimelinePropertiesChanged`. WinRT raises them on thread-pool threads, whose handlers
  only wake one `breve-media` thread; it reads the session (and decodes the art, scaled down by WIC) and sends the
  result to the UI thread over a channel. Between events nothing runs (but for the progress bar and the level
  bars while they are on screen, below), and a change while the notch is hidden doesn't render.
- **The progress bar** is carried forward from the app's last report of its position, which apps send rarely
  and not always on pause, so `model::media` holds the position where it got to when playback stops. While the
  player is open and the track playing, one redraw is booked for each new second; anything else books none.
- **The level bars** move with the default output device's peak meter (`IAudioMeterInformation`, what the
  volume flyout draws), so they follow everything playing, not only the session shown; capturing the app's own
  audio would need a loopback stream, far heavier. While the peek or the player shows them and the track plays,
  the meter is read about 12 times a second (each read is a whole redraw of the island, a few ms of CPU; measured
  at about 2.5–3% of a core on top of idle), and reopened each second to follow a change of output device.
  Otherwise it is let go and nothing is booked. `model::levels` gives the bars an automatic gain (a quiet track
  fills them as a loud one does) and ripples each beat out from the middle. They take a colour averaged from the
  art's vivid pixels, lifted to read on black, or white when the art has none.
- **A long title** scrolls side to side in the player (`model::marquee`): it rests two seconds at each end and
  glides between at 30 px/s, read off the title line's own scroll extent, so no text is measured. Only a glide
  books frames; a rest books one wake for its end, and an open notch that closes books nothing more.
- **Buttons** go to the same thread, which calls the session's `Try*Async` without waiting; the icon changes
  when the app reports its new state.
- **Seeking** goes the same way, once, where the pointer lets the bar go (`model::media::Seek`): asking on every move
  would stutter through the song. The bar stays there without waiting (`Event::Sought`), as apps report a new position
  late or not at all, and goes back if the app refuses (`Event::SeekRefused`). An app says whether it takes a position
  (`IsPlaybackPositionEnabled`, MPRIS's `CanSeek`); where it doesn't the bar isn't a control, and a drag on it pulls
  the player out like one anywhere else. MPRIS wants the track named; for a player that names none it is asked for a step
  from where it is.

## Floating player

- **Its own window, made at launch**, hidden as a 1 px window with an empty region, for the stash's reason: made
  later, its creation would take the foreground. `BREVE_NO_MEDIA` makes none.
- **Its own copy of what is playing.** `Media::apply` hands every update from the media thread to the player
  too, art included (`Update` is cheap to clone; the art is shared). The island never reads the player's entity
  in its render: GPUI redraws every window that read an entity whenever that entity notifies, so the island would
  redraw with each of the player's frames. What the open notch needs (whether the player is out) is a flag the two
  share (`floating::Handle`).
- **Pulling it out** hands the press to Windows' move loop: once the notch's player has been dragged a few pixels,
  the floating player is placed at its full size with its art under the pointer, then the island lets go of the
  mouse and the player is posted `WM_NCLBUTTONDOWN` on its caption (`win32::grab`). The move loop keeps the
  pointer's offset from where the window was when it started, so the window must already be in place: it is not
  sprung in, and the post is queued after the move its render asked for. The loop pumps messages, so it is
  posted, never sent from a handler.
- **On Linux** the level is a `parec` recording of the default output's monitor (`src/linux/meter.rs`). The meter is
  reopened every second, so the meters share one recording, which ends with the last of them; a change of output
  is the sound server's to follow.
- **Cost on screen.** It may stay up all day, so it redraws less than the notch: the level bars move only while
  the pointer is over it (and its hover is checked against the real pointer each frame, so a lost "leave" can't
  keep the meter open); Mini has no clock and books nothing while a song plays; Player and Expanded redraw once
  a second for the clock. The title is cut short rather than scrolled.
- **The cover** is decoded once per track at a second, larger size beside the notch's art (the same thumbnail,
  two WIC transforms): the notch's small art would blur at the cover's size, and the cover is more texture
  than the notch needs.
- **Saved** as `HKCU\Software\breve\Player` (`x,y,size,open|closed`, `model::player`) when it opens, closes,
  changes size, or stays put after a move. A run with `BREVE_STATE` or `BREVE_PLAYER` set neither reads nor
  writes it, so a live check never meets the developer's own player.
