# Changelog

## 3.1.0 — 2027-01-01

### Acknowledgements

Special thanks again to **@RomRider** (Jérôme Wiedemann) for the upstream
designs that inspired the provider source column, grouped search panels,
configurable keybindings, and daily release check in this release.

### Redesigned default layout and custom pane editor

- Rebuild the default (`classic`) view to match the `panes` layout with the
  large `Now Playing` player on top: a borderless `MA-TUI` version badge next
  to the `Search`, `Queue`, `Help`, and `Settings` boxes, a 10% wider
  `Library` and `Players` sidebar, single-line tables, grouped search panels,
  and a wide-screen `Queue` column (#159, #167, #168).
- Add a composable pane-tree layout engine (`Layout::Custom`) and interactive
  live-preview editor (**?** → *Customize layout…*) to reorder, swap, toggle,
  resize, flip splits, or switch between big and compact players (#159, #160).
- Keep the compact bottom-player `panes` layout as a built-in option under
  **F2 → Layout** (#159, #167).

### Colored music provider sources and community catalog

- Show music provider sources by default (`source = "column"`, configurable
  between `"column"`, `"code"`, and `"off"` under **F2 → Music source**) (#157).
- Cover 122 built-in and `music-assistant/community-catalog` providers
  (including PinePods, KEXP, Bilibili, Audioteka, PodMe, JRiver, MPD Library,
  myNoise, WiiM DLNA, and more), rendering both short codes and full provider
  names in their brand colors (#157, #169).

### Grouped search, modal pop-ups, keybinding customizer, and update alerts

- Group search results by kind into separate panels (`Tracks`/`Artists`,
  `Albums`/`Playlists`, `Radio`/`Audiobooks`/`Podcasts`) with `Tab`/`Shift-Tab`
  navigation, wheel targeting, and `F5` local filtering (#158).
- Render confirmations (quit, clear queue, playlist/bookmark removal) and text
  input prompts as centered modal pop-ups by default (`modal_popups = true`,
  toggleable under **F2 → Modal popups**) (#161, #165).
- Add configurable `[keys]` shortcuts and an interactive **F2 → Shortcuts** tab
  (`Ctrl-←/→` or click to switch tabs; `Enter` rebind, `a` add, `Del` remove,
  `r`/`R` reset) (#162, #163).
- Add a daily, rate-limit-free GitHub Releases check (`check_updates = true`,
  toggleable under **F2 → Check for updates**) with a subtle in-UI badge and a
  release link printed on exit (#164).

### Artwork and security fixes

- Request `fmt=jpeg` from Music Assistant's `/imageproxy` (enabling
  `flatten_transparency` on MA 2.11+ so transparent PNG covers decode cleanly),
  prioritize `proxy_id` across all image slots with `path`+`provider` and
  parent album/podcast fallbacks, and lower the `classic` cover height
  threshold (#165, #166).
- Update `zbus` from `6.10.0` to `6.12.0` to resolve `RUSTSEC-2026-0752` (#165).

## 3.0.0 — 2026-12-31

### Acknowledgements

Special thanks to **@RomRider** (Jérôme Wiedemann) for the extensive work on
`RomRider/ma-tui` that shaped this release — from the rebuilt settings screen,
custom colors and transparent themes, instant local filtering, audio quality and
DSP path display, and queue item actions, to the playback stability fixes and
layout polish brought back upstream.

### Settings and live configuration

- Rebuild the F2 settings screen into a two-panel layout covering every option,
  with `Tab`/`Shift-Tab` panel navigation, `Up`/`Down` field selection, mouse
  click and wheel support, and preserved saved credentials so playback and
  display settings can be edited even while the server is unreachable (#137).
- Keep playback running while settings are open and apply display changes live
  without restarting the local audio session (#138).
- Add `track_action` (`menu`, `play`, `play_from_here`, `play_next`,
  `add_to_queue`), `spectrum = "off"`, `stream_format` (`pcm16`, `pcm24`,
  `flac`, `opus`), `remember_volume`, `confirm_quit`, `audio_details`
  (default `true`), `braille_seek_bar`, `player_buttons`, and `library_hidden`
  entry visibility — all configurable from F2 settings (#139, #142, #143, #148,
  #151).

### Custom colors and transparent themes

- Add custom `colors.toml` palettes reloaded live alongside Omarchy themes,
  support transparent backgrounds (`none`/`transparent`), and add an interactive
  color editor inside F2 settings (#144).

### Instant filtering, navigation, and layout parity

- Add instant local list filtering (`F5`) for music pages, the queue, and search
  results in both `panes` and `classic` layouts (#147, #149).
- Add a queue item menu (`P` / right-click) with Go to album and Go to artist
  navigation, `b`/`F3` home reset in `classic`, and `Tab` access to the library
  sidebar in `panes` (#136, #141, #149).
- Show audio file format and DSP signal path (`bit-perfect`, `levelled`, `DSP`,
  `crossfade`, playback speed) when `audio_details = true` — directly below the
  artist name in `classic` and in the play bar border in `panes` — and improve
  `panes` queue columns (#145, #151).
- Add optional braille seek bar and clickable player buttons in both layouts,
  remaining time display, a 1-row gap between the spectrum and seek bar, mouse
  controls and a queue toggle in `panes`, and single-click speaker selection
  plus `classic` mouse polish (#146, #148, #149, #151).
- Streamline the `classic` bottom hints area to two rows total when
  `key_hints = true`: remove routine `Local audio` status lines (trouble states
  and connection messages still appear on the bottom divider rule) and share row
  1 with the clickable `/ Search · ? Help · F2 Settings` reminders (#151, #152).

### Desktop notifications

- Attach playing track album art to desktop track notifications over D-Bus
  (`image-data`), fetched asynchronously with bounded size/timeout and
  single-entry caching (#150).

### Playback stability and polish

- Guard against stale pre-seek playback positions for 2 seconds after a seek,
  hold near-start positions across track transitions on both the progress bar
  and MPRIS, and isolate `XDG_CONFIG_HOME` in `tests/settings_smoke.py` (#135).
- Hold the previous speaker's queue and play bar display briefly while a newly
  selected speaker's queue loads so the view stays steady when switching
  speakers (#136).
- Sort players consistently, remember local volume across restarts, clarify
  offline state, auto-expire routine status notices, quiet visible commands, and
  show search status indicators (#139, #140).

## 2.0.0 — 2026-12-30

### Interface

- Add an optional `layout = "panes"` layout (also in F2 settings; `classic`
  remains the default) with bordered panes, one line per item in columnar
  tables, a library and players sidebar, a six-row play bar at the bottom, and
  a dedicated queue column on wide terminals (`>= 150` columns).
- Add optional mouse support (`mouse = true` or **Mouse** in F2 settings; off
  by default so plain terminal text selection keeps working): click to select
  and open, single-click navigation in the `panes` sidebar, scroll wheel over
  lists and volume over the player, click the progress bar to seek, click the
  play state to toggle playback, and right-click for the playback menu.
- Keep pane key hints visible on menus, details/lyrics, and library filters
  when `key_hints = false`, show non-placeholder folder details (such as album
  counts) in the `panes` layout, and keep the first menu section heading
  visible when reopening a menu.
- Keep the previous search query when pressing `/` again (`Ctrl-U` clears it),
  and return to search results on `Esc` or `Backspace` from pages opened out of
  search results without piling up history.
- Clear stale queue errors from the status line once the queue loads or another
  player is selected.

### Music and lyrics

- Add **Appears on** below **Top tracks** on library artist pages for Music
  Assistant 2.11+ (API schema `>= 133`), showing the album count and opening
  the list of albums the artist appears on.
- Fall back to an available provider mapping when looking up lyrics for a
  library track whose cached server lyrics are empty, and raise the lyrics
  request timeout to 90 seconds to accommodate LRCLIB rate limiting.

### Playback, local audio, and MPRIS

- Count playing queue positions from `elapsed_time_last_updated` adjusted for
  clock skew via HTTP `Date` headers, and advance the measured position before
  taking MPRIS snapshots so desktop players do not see spurious backward seeks.
- Translate legacy `sendspin` 0.4.0 message names (`state` → `available`,
  `static_delay_ms` → `output_delay_ms`, moving `supported_commands` to
  `client/state`) for Music Assistant 2.11+ (API schema `>= 133`) via
  `src/sendspin_wire.rs`.
- Send `client/goodbye` when quitting, receiving `SIGTERM`/`SIGHUP`, or when
  the controlling terminal closes, and detect closed terminals with `poll`
  (`rustix`) plus a 5-second watchdog so crossterm does not spin on a gone PTY.
- Enforce a single local-speaker instance per `player_id` using an
  `XDG_RUNTIME_DIR` lock (shared across Flatpak instances under
  `$XDG_RUNTIME_DIR/app/$FLATPAK_ID`), letting additional copies act as remote
  controls and take over audio and MPRIS when the first copy exits.

### Dependencies

- Add direct dependency `rustix` 1 (`event` feature, already present in the
  locked graph).
- Update `tokio` to 1.55.0, `zbus` to 6.10.0, `uuid` to 1.30.0, and `zune-jpeg`
  to 0.5.19.

## 1.4.0 — 2026-12-25

### Album art

- Draw covers as real full-colour images in terminals supporting the Kitty
  graphics protocol (`album_art = "kitty"` or `album_art = "auto"`). `auto`
  queries Kitty graphics before Primary Device Attributes, preferring Kitty,
  then Sixel, then half blocks, while keeping half blocks in `tmux` and
  `zellij`.
- Fetch 512-pixel covers from Music Assistant's image proxy for Kitty and Sixel
  instead of 80 pixels, while keeping 80 pixels for half blocks.
- Size Kitty and Sixel covers from the terminal's reported pixel cell size so
  covers stay square on screen and in `ma-tui --check-art`.
- Clear any active cover region when shrinking below the 50×16 minimum size, and
  delete and flush Kitty images on exit via an RAII cleanup guard before leaving
  the alternate screen.

### Interface

- Add `key_hints` (`true` by default) to replace the bottom status and key-hint
  block with a single status line (`key_hints = false`), giving those rows to
  the panes. `? controls` sits on the right when space permits, local audio
  appears only on trouble states (`reconnecting`, `recovering`, `failed`, or
  `unknown`), and menus, details, filters, and search still show their keys.
- Expose **Show key hints** as a toggle in the F2 settings screen.

### Dependencies

- Update `zbus` to 6.7.0, `tokio` to 1.54.2, and `zune-jpeg` to 0.5.17.

## 1.3.0 — 2026-12-22

### Music

- Play an album or playlist from any of its tracks: **H** on the highlighted
  track, or **Play from here** in its menu, replaces the queue with that track
  and everything after it.
- **L** shows the playing track's lyrics, and **Lyrics** in a track's menu shows
  that track's. Timed lyrics follow playback line by line. MA-TUI asks Music
  Assistant for them only when you open them.
- Edit a playlist from its page, where Music Assistant lets you: **Delete**
  removes the highlighted track after asking, and on Music Assistant 2.11
  **J** and **K** move it down and up. The same entries are in the track's menu.
- Albums, playlists and artists with more than 500 items are listed whole on
  Music Assistant 2.11.

### Bookmarks

- On Music Assistant 2.11, mark a place in the playing audiobook or podcast
  episode, go back to it, or remove it, from **Bookmarks** in the playback
  controls. Removing asks first.

### Sleep timer

- Now Playing shows a running sleep timer and the time left.
- On Music Assistant 2.11 the timer can also stop at the end of the current
  track, episode, audiobook or chapter, from **Sleep timer** in the playback
  controls.

### Local audio

- Recognise MA-TUI's own speaker on Music Assistant 2.11. Stable 2.11 gives
  every player an id of its own and names the Sendspin client separately, so
  the speaker was neither selected at startup nor treated as local.
- Move the embedded Sendspin client from 0.3.8 to 0.4.0, which corrects drift
  more gently and follows the current clock filter. Stream events now arrive in
  one order. Volume, mute and delay are still confirmed to the server only once
  the local output has applied them.
- Buffer underruns no longer appear in the local audio diagnostics or rebuild
  the output after three in ten seconds. The audio backend recovers from them
  itself, and 0.4.0 does not report them. An output that stops asking for audio is still rebuilt.

### Music Assistant compatibility

- Target stable Music Assistant 2.11.1. 2.10.x keeps working as before. Local
  playback was checked against disposable 2.11.1 and 2.10.16 servers with
  silent output, and by ear on a PipeWire laptop. 2.11 accepts this client through its
  **Allow older Sendspin devices and apps** setting, which is on by default.

### Dependencies

- Update `zbus` to 6.6.0.

## 1.2.1 — 2026-12-09

### Podcasts and event stream

- Ignore mid-playback `media_item_played` progress heartbeats (`is_playing: true`,
  `fully_played: false`) emitted every ~30 seconds for scrobblers without a
  playlog update, stopping progress-tracking views such as **Unplayed
  podcasts** from reloading twice a minute during active playback. Settled
  (`is_playing: false`), finished (`fully_played: true`), and `playlog_updated`
  events still trigger refreshes immediately.

### Dependencies

- Security updates for `url` (RUSTSEC-2026-0592) and `serde_json` 1.0.157
  (RUSTSEC-2026-0649, RUSTSEC-2026-0650, RUSTSEC-2026-0659), and updates to
  `zbus` 6.5.0, `clap` 4.6.10, `anyhow` 1.0.105, `uuid` 1.29.3, `serde` 1.0.230
  and `pin-project-lite` 0.2.19.

## 1.2.0 — 2026-11-13

### Podcasts and audiobooks

- Chapters of the playing audiobook or episode are loaded and shown in the
  playback controls. ( and ) step to the previous or next chapter, and ( restarts
  the current one after its first few seconds. An audiobook can also be started
  at a chosen chapter from **Chapters…** in its item menu. Music Assistant 2.10.9
  ignores a chapter start for a podcast episode, so an episode's chapters are
  reached once it is playing.
- **i** in Music or Search opens a details pane for a podcast, episode or
  audiobook: show notes, date, people, season and episode numbers, and links.
  Remote descriptions are reduced to plain text: markup is dropped, entities
  are decoded, and control and invisible formatting characters are removed.
- Episode rows show their publish date and, where the feed gives them, season
  and episode numbers.
- Episode listings are paged and ordered by the episode's position, newest
  first, so a show longer than one server page can be read in full.
- **Unplayed podcasts** asks Music Assistant 2.11 to filter finished episodes
  itself, and follows each show's pages past a run of finished ones. On 2.10.x
  each show's episodes are read and filtered here, as before.
- Transcripts (Music Assistant 2.11): **t** in an episode's details reads its
  transcript when the server has one. While that episode plays, the pane follows
  the line being spoken and names the speaker. Scrolling by hand stops
  following, and **End** resumes it. Very long transcripts are shortened, and
  the pane says so.

### Music Assistant compatibility

- Target stable Music Assistant 2.10.9. MA-TUI reads the server's API schema
  version and uses the 2.11 forms where they differ: the new library sort
  arguments, and the per-user favourites event, including for rows shown under
  a provider's URI. Year sort is not offered for tracks.
- Features that need 2.11 stay hidden on 2.10.x, where behaviour is unchanged.

### Local playback

- Move the embedded Sendspin client from 0.3.7 to 0.3.8. It holds back sync
  corrections while a freshly opened output stream's reported delay settles,
  which stops several seconds of up-to-4% speed correction after playback
  starts on some ALSA-over-PulseAudio/PipeWire setups, and it adds unsigned
  24-bit output. The protocol and MA-TUI's use of the API are unchanged.
- Live checks with 0.3.8 passed registration, stream start, monitored
  non-silent output, seek, pause and resume, volume and mute events, a track
  change and reconnect against disposable 2.10.9 and 2.11.0b8 servers and a
  2.10.4 server. Output went to ALSA's null sink, so audible playback was not
  checked.

### Dependencies

- MPRIS moves to zbus 6. Tokio, rustls-webpki/webpki-roots, quinn-proto and
  quinn-udp are updated for RustSec advisories.

### Not yet validated

- The 2.11 features were tested against recorded fixtures and a disposable
  2.11.0b8 server, not a real 2.11 library.

## 1.1.1 — 2026-10-09

### Music Assistant compatibility

- Target stable Music Assistant 2.10.5, retaining the Sendspin 0.3.7 client and
  existing HTTP, event and local-audio integration. No 2.11-only features are
  included.
- Align offline connection fixtures with server version 2.10.5 and API schema
  65. A disposable real 2.10.5 server also passed authentication, local-speaker
  registration, synthetic audio into ALSA null, progress, live volume updates,
  and queue clearing from the terminal.
- Update compatibility and package guidance without relabeling historical
  2.10.2 physical-playback results as 2.10.5 validation.
- Add disposable-container Flatpak build/verification with private keyring and
  null audio output. Sandbox, terminal/controller and silent audio checks pass;
  physical desktop playback and media-key qualification remain unperformed.
- Keep bounded audio-byte reservations compatible with Rust 1.99's atomic API
  deprecation without raising the compiler requirement or changing queue limits.

Music Assistant 2.10.3 changed the server's autoplay default to off. Queues
following that default may stop at the end; MA-TUI's autoplay control remains
available. The server's resume, grouping and reconnect fixes require no new
MA-TUI command format.

## 1.1.0 — 2026-09-25

### Queue and playback

- Clear the active queue directly from Queue with `c`, stopping playback.
- Select individual playable tracks with `x` in Music or Search, then use `A`
  to choose **Replace queue** or **Add to queue** in displayed order. `a` still
  immediately adds a highlighted track; for an album, playlist or provider
  folder it now offers those same two choices. Albums and playlists go to Music
  Assistant by their own URI; folders use only their immediately listed
  available, playable children. Multi-track operations stop on the first
  failure without rolling back earlier changes.

### Local audio and desktop packaging

- Fix false `Local audio · ready` status: a connection or stream announcement
  alone is not ready; ready requires decoded audio accepted by the local output
  path. Connected/buffering can still await audio, while recovering reports
  transient output recovery.
- Accept Music Assistant's cached post-`stream/start` audio burst while local
  output opens. The worker handoff is bounded by 1024 items and 2 MiB encoded
  audio; a real bound violation now fails visibly instead of reconnecting
  indefinitely.
- Show concise `Local audio · <state>` and short safe connection/output reasons,
  optionally followed by the current queue item's file codec, bitrate or compact
  resolution. Raw server, device and timing diagnostics remain hidden.
- Add an MA-TUI application icon to native, Arch and Flatpak packages. The
  Flatpak clears inherited `NO_COLOR` so the Omarchy palette remains visible.

### Interface

- Spell out bottom key hints for playback menus, queue edits, paging, sort,
  filter, transport and controls instead of ambiguous abbreviations.

## 1.0.0 — 2026-09-23

First 1.0 release. The stated scope is complete and stable; the README's Known
limitations still apply.

### Desktop integration

- Register `org.mpris.MediaPlayer2.ma_tui` on the session bus while connected,
  so media keys, `playerctl` and compatible desktop bars can show and control
  the selected player. `mpris = true` is the default; a second instance keeps
  running without MPRIS if the name is already owned.
- Add optional desktop track notifications. `notifications = false` remains the
  default; when enabled, each new playing track replaces the prior notification.
- Add Flatpak permissions to own the MPRIS name and talk to
  `org.freedesktop.Notifications`, without granting full session-bus access.

- Show the version in the interface header and settings title.

### Favourites and library

- Add `f` for the highlighted Music/Search item and `F` for the playing item to
  toggle favourites, with a heart marker in listings. The item menu can also add
  provider items to the library; Music Assistant makes favouriting a library add.
- Add Favorite albums, artists, playlists and radio shelves after Favorite
  tracks. Library and favourite listings update when the server reports media
  item additions, changes or deletions.

### Browsing

- Add Recently played to Home, using up to 50 fully played items from Music
  Assistant's play log.
- Add previous-page `[` alongside `]`, sort cycling with `o`, and server-side
  filtering of the current library listing with Ctrl-F.

### Radio and playlists

- Add **Start radio** to the item menu, replacing the selected queue with a
  dynamic radio playlist seeded from a track, album, artist or playlist.
- Add **Add to playlist…** with editable playlist selection or creation, and
  **Save queue as playlist…** in the controls menu. Playlist additions run in
  the background on Music Assistant.

## 0.9.3 — 2026-09-17

- Recover from local audio output stream failures automatically, with up to
  three delayed retries. Each attempt reopens the configured output and
  reconnects the local speaker, discards stale audio, and preserves the current
  volume, mute and delay. Persistent failures remain visible.
- Keep the stream connected after isolated recovered output underruns, and
  monitor callback progress so a stalled output enters bounded recovery.
- Allow the exact transient ALSA `snd_pcm_avail_delay` I/O error a bounded
  recovery period, requiring fresh callbacks before treating it as recovered.
  Repeated errors cannot extend the deadline; unknown I/O errors remain fatal
  to the current stream.
- Show local output format, callback frames and gaps, underrun counts and
  timing-error recovery counts, backend and pending recovery in diagnostics.
- Add optional `output_buffer_frames` configuration (256–8192 frames per
  channel), retaining the audio backend's default when omitted.
- Keep polling player and queue state every two seconds until the event stream
  connects and authenticates. A socket that never opens no longer leaves the
  interface waiting thirty seconds between updates.
- Report an incomplete **Unplayed podcasts** list when any show's episodes
  cannot be loaded, instead of silently displaying an empty or partial result.
- Refresh **Unplayed podcasts** when listening progress changes, including
  episodes marked played or unplayed in another client.
- Default local startup volume to 50 percent. Explicitly saved volume settings
  are preserved.
- Declare RTKit as an optional Arch dependency and document host audio
  scheduling support for native and Flatpak installations.
- Build the optimized release executable on GitHub Actions and verify its
  source, lockfile and binary identity before packaging. Release build metadata
  records the actual compiler and GitHub run.

## 0.9.2 — 2026-09-17

- Add a screenshot to the README.
- Trim the README's install steps to read the same across releases instead of
  hardcoding a version.
- Drop the stale "(Flatpak Beta)" label from the Flatpak desktop entry's name;
  0.9.1 was already the first release that was not a beta.
- Draw a rule between the player list and the queue instead of leaving blank
  space, matching every other section boundary in the layout.
- Show the actual reason a local audio stream failed instead of always the
  same generic message. `sendspin`'s stream-error text is now read and
  displayed (control-character-stripped, capped at 512 characters); previously
  it was captured but never read, so a real failure and an unknown one looked
  identical. No logger was added: `sendspin`'s own protocol logging can embed
  raw server payload text as low as debug/trace (and in one case even at
  error level), which this module's existing sanitize-only policy exists to
  avoid.

## 0.9.1 — 2026-09-16

- Update rustls to 0.23.45 for RUSTSEC-2026-0285, which 0.9.0 shipped. Rustls
  accepted TLS 1.3 handshake messages sent at the wrong encryption level. The
  handshake transcript stays authenticated, so this could not be used to alter
  or complete a handshake; the effect is that a peer could send messages in
  plaintext that should have been encrypted without the connection being
  refused. Update if you connect to Music Assistant over HTTPS.
- Update uuid to 1.26.1.
- The advisory audit now runs on main, on demand and weekly rather than on every
  pull request, where an advisory published after a branch was opened failed it
  for reasons unrelated to its contents.
- Correct the README, which still described a visualizer with a `v` key, a
  spectrum panel and a full-screen view. None of those exist: the spectrum is
  part of the player. Album art was undocumented.

## 0.9.0 — 2026-09-16

First release under the name **ma-tui**, and the first that is not a beta. It is
pre-1.0: the scope below is complete and exercised, but the limitations at the
end of the README are real and unchanged.

### The interface learns about changes instead of asking

- Music Assistant's `/ws` event stream replaces polling. State changes arrive
  when they happen rather than up to two seconds later, and the playback
  position comes straight from the server's own clock, costing no request at
  all. Polling is kept as a fallback — two seconds with no stream, thirty with
  one — so a socket that dies quietly cannot leave the interface stale. The
  header says which of the two is in use.
- The position on screen runs between updates instead of freezing and jumping.
- The interface redraws only when something changed, rather than twenty times a
  second regardless, and reading the library no longer delays a transport key.

### Podcasts and audiobooks

- Podcast and audiobook libraries, a podcast's episodes, and the shelves the
  server maintains: **Continue listening** and **Recently added**.
- **Unplayed podcasts**, assembled here because the server has no filter for it.
- Episodes and audiobooks show their resume point or that they are finished, and
  can be marked played or unplayed. Marking needs no speaker: it is a library
  edit. Progress set elsewhere — in Audiobookshelf or the web interface —
  appears without a refresh.
- A row says what its item belongs to: the show for an episode, the artists and
  album for a track, the authors for an audiobook.

### The player leads

- The layout is built around the player: what is playing, where, how far in, and
  what it sounds like. Panes are separated by rules rather than boxes, the queue
  is a table with a state column, and the focused pane's heading is filled so it
  is findable at a glance.
- The spectrum is part of the player rather than a mode, drawn in braille for
  four times the vertical resolution of block characters. `spectrum = "blocks"`
  restores the block ramp for a font without braille coverage.
- Album art, drawn as sixel where the terminal draws it and as colour half
  blocks everywhere else. `album_art` selects between them, or turns it off.

### Renamed

- The project is **ma-tui**, displayed as **MA-TUI**. The former name shared a
  binary with an existing Matrix TUI also called `matui`. Every earlier name is
  still read where one exists — the `local-matui` and `matui` configuration
  directories and keyring entries, and the `LOCAL_MATUI_TOKEN` and `MATUI_TOKEN`
  overrides — so an existing installation keeps working without re-entering
  credentials. Nothing is copied, moved or deleted, and a saved `player_id` and
  `player_name` are untouched, so Music Assistant sees the same speaker.

## 0.1.0-beta.2 — 2026-09-08

- Rename the project to **local-matui** to avoid clashing with other projects:
  the command, crate, Arch package, desktop entry and repository are now
  `local-matui`, the Flatpak application ID is `io.github.brdweb.LocalMatui`,
  settings live in `local-matui/config.toml` and the token override is
  `LOCAL_MATUI_TOKEN`. Existing installations keep working without re-entering
  credentials: a pre-rename `matui/config.toml`, keyring entry and `MATUI_TOKEN`
  are still read while no current equivalent exists. Nothing is copied, moved or
  deleted, and Music Assistant sees a new speaker identity only if you create
  one. This release replaces v0.1.0-beta.1, which was withdrawn: it was
  published under the former name only hours earlier and is superseded here.

- Rework the controls and layout: the queue stays beside the music browser, the
  header carries transport state, volume, mute and shuffle/repeat, and the hint
  lines follow the focused pane. **p** is now play/pause with tracks on
  **<**/**>**, **z**/**l** toggle shuffle and cycle repeat, **s** stops, and Esc
  cancels or steps back instead of switching panes.
- Volume keys use the server's `volume_up`/`volume_down` commands instead of
  reading the level first, and seeking resolves the target from the displayed
  position, so neither issues a request per keystroke.
- Group the controls menu under headings and add **/** to filter it.

- Add a spectrum visualizer over Local Matui's own local playback, as a panel or a
  full-screen view, cycled with **v**. Analysis uses only decoded samples this
  process is scheduled to emit; a remote speaker, disabled local audio or muted
  output shows the reason rather than invented motion.

## 0.1.0-beta.1 — 2026-09-08

First private beta for Omarchy/Arch Linux x86-64, targeting Music Assistant 2.10.2.

- Browse library and provider music, open collections, search, and choose play-now,
  play-next or add-to-queue actions for individual items or whole collections.
- Control remote speakers and expose this computer through embedded Sendspin 0.3.7.
- Configure Music Assistant using a password or profile token, with masked input,
  terminal paste support and desktop keyring persistence.
- Follow live Omarchy theme changes and expose playback, volume, grouping, source,
  sleep-timer and queue controls.
- Correct local prebuffer limits and automatically select universal-player wrappers.
- Ship a native Linux archive, Arch package, Flatpak bundle, source archive, build information,
  checksums and bundled third-party notices.

Local and remote playback are confirmed on the development laptop. Prolonged
playback, other hardware/server versions, live codec changes, server restart
during streaming, acoustic latency and multi-room synchronization need further
testing. This beta does not administer Music Assistant users, providers or DSP.
