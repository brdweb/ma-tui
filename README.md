# MA-TUI

A Linux terminal controller and local speaker for [Music Assistant](https://www.music-assistant.io/).
Browse music, manage queues, control network speakers, or play audio on the
computer running MA-TUI. Built with Rust + Ratatui and embedded **sendspin-rs**;
no companion player process is required.

- Browse and search library and provider content; favourite items, add provider
  items to the library, and choose where to play them.
- Control transport, volume, groups, sources and queues from the terminal, media
  keys or desktop bars.
- Start a dynamic radio playlist from a track, album, artist or playlist; add
  items to editable playlists or save the current queue as one.
- Follow podcasts and audiobooks: continue listening, unplayed episodes, resume
  points, and marking episodes played.
- See album art and a spectrum of MA-TUI's own output while it plays.
- Save credentials in the desktop keyring; follow live Omarchy theme changes.

MA-TUI targets **Music Assistant 2.11.1** and also works with 2.10.x. Its 1.0 scope is complete and stable,
but other server versions and audio devices may behave differently.
See [Known limitations](#known-limitations).

![MA-TUI showing the player, speaker list and music browser](docs/images/screenshot.png)

## Installation

Download the Flatpak bundle, Arch package or Linux x86-64 archive along with
`SHA256SUMS` from the [latest release](https://github.com/brdweb/ma-tui/releases/latest),
then verify them in the download directory:

```sh
sha256sum --ignore-missing -c SHA256SUMS
```

```sh
# Flatpak (any distribution)
flatpak install --user ./ma-tui-*.flatpak
flatpak run io.github.brdweb.MaTui

# Arch Linux / Omarchy
sudo pacman -U ./ma-tui-*.pkg.tar.zst
ma-tui
```

Checksums verify file integrity; packages are not signed. Each download bundles
installation instructions and third-party notices, and release notes are in
[CHANGELOG.md](CHANGELOG.md). The Flatpak keeps a separate profile from a native
install — see [Flatpak setup and permissions](packaging/flatpak/README.md). On
other distributions use the Flatpak, the x86-64 archive, or
[build from source](#build-and-local-install). Run MA-TUI as your normal desktop
user, not with `sudo`.

Native and Flatpak packages install the MA-TUI icon in the desktop application
catalog; it identifies this terminal-launched application without changing its
terminal-first interface.

## Getting started

```sh
ma-tui                 # Opens connection setup when there is no saved login
ma-tui --setup         # Edit connection/login and local speaker settings
ma-tui --demo          # Offline preview; never connects or opens audio
```

Press **F2** for the settings and **? / F1** for playback controls. Set the
server URL, speaker name and audio output, then select **Test connection and
save**. Once there is a login, leaving the credentials empty keeps it, and saving
the other settings does not need the server. The settings screen takes either a Music Assistant username/password or a
profile access token; Home Assistant/OAuth users create a profile token in Music
Assistant and paste it in the masked token field. Use the direct Music Assistant
base URL, not a Home Assistant dashboard or ingress link.

Passwords are never saved; the resulting token goes to the desktop Secret Service
keyring via `secret-tool` (`libsecret` on Arch). Unlock the keyring if saving
fails. `MA_TUI_TOKEN` works as a temporary environment override.

New setup enables **Use as a speaker** by default: MA-TUI
registers its persistent Sendspin identity and selects it when it appears.
Registration issues no play command, but Music Assistant can send audio to the
endpoint. Changing the server or a speaker setting other than the volume restarts
it; quitting stops local audio. `--remote-only` and `--local` override registration.
Only one running MA-TUI is the speaker; another one started beside it says so and
is a remote control for it, until the first one has quit and it takes its place.

Local audio follows the desktop's ALSA/PipeWire routing; an explicitly selected
missing device fails visibly rather than falling back, and `--list-devices` lists
the options. Local means the computer running MA-TUI — over SSH, audio does not
follow you to the SSH client.

Local startup volume defaults to 50 percent; a saved `volume` setting overrides
it. With `remember_volume = true` (**Remember volume** in the settings) the
speaker starts with the volume it was last set to instead, which is kept in
`~/.local/state/ma-tui`. Isolated ALSA underruns and a known transient timing-query error can recover
without reconnecting if output callbacks resume. Repeated errors, stalled
callbacks or other output stream
failures trigger up to three delayed recovery attempts, preserving the current
volume, mute and delay while discarding buffered audio. If recovery fails,
**F2**, then **Esc**, restarts the local speaker.
`stream_format` (**Stream format**) says what to ask the server for first:
`pcm16` (the default), `pcm24`, `flac` or the lossy `opus`. A playback quality
set for the player in Music Assistant comes before it.
The optional `output_buffer_frames` setting requests 256–8192 output frames per
channel; omit it to keep the audio backend's default buffer size. Larger buffers
can help underruns at the cost of added latency.
For output or realtime-scheduling problems, see
[local audio troubleshooting](docs/audio-troubleshooting.md). RTKit is optional
host support, installed separately when needed; it is not bundled as a daemon.

Non-secret settings live at `$XDG_CONFIG_HOME/ma-tui/config.toml` (mode 0600);
`--config PATH` selects another file and `--init` creates one without overwriting
an existing file. Keep `player_id` unchanged to retain the same Music Assistant
speaker identity; `player_name` is what this computer advertises. `spectrum`
(`braille`, `blocks` or `off`), `braille_seek_bar` (`false` by default), `player_buttons`
(`false` by default) and `album_art` (`auto`, `kitty`, `sixel`, `blocks` or
`off`) choose how the player draws; `key_hints` (`true` or `false`, also in F2
settings) controls the bottom key hints and `layout` (`classic` or `panes`, there
too) how the screen is arranged. `mpris = true` enables desktop player integration;
`notifications = true` enables track notifications. Configurations and keyring
entries from the former `local-matui`/`matui` names are still read while no current
one exists. Do not put tokens in TOML or Git; prefer HTTPS outside a trusted LAN.

## Playback and player controls

The default `classic` layout arranges bordered panes with the big player on top,
speakers and queue stacked in the left column, and the music browser, search
results, or a menu in the right column so the queue stays visible while you
browse. `layout = "panes"` keeps the sidebar-and-bottom-playbar arrangement as a
second built-in option, and `layout = "custom"` renders a user-defined
`[custom_layout]` pane tree from `config.toml` (also editable live via **?** →
**Customize layout…** to move, resize, flip splits, toggle panes, or switch
between the big and compact player). Local audio states use `connected` (the local-audio session is connected
but may still await a stream or audio), `buffering` (a stream is configured but
has not yet delivered playable audio, or was cleared), `ready` (a nonempty
decoded audio buffer for the current stream has been accepted by the local
output path, not merely that the server connected or announced a stream; it does
not guarantee sound from the speakers), and `recovering` (transient output
recovery). Routine local-audio status is omitted from the `classic` key hints
area; failed and reconnecting states still show a short fixed connection/output
reason on the bottom divider, never raw server or driver diagnostics.
The player shows the quality of the file in both layouts when `audio_details = true`
(the default, toggleable under **Audio details** in F2 settings): directly below
the artist name in `classic`, and in the play bar border in `panes`, whichever
speaker plays it. Where Music Assistant reports it, the format sent to
the speaker follows if that is another one, then **bit-perfect** or what was done
to the sound: **levelled** (volume normalization), **DSP**, **crossfade** and the
playback speed. The speaker itself may still convert it.
The bottom two hint lines name the keys for the focused pane and the transport,
sharing the first line with the `/ Search · ? Help · F2 Settings` reminders when
room permits. Set `key_hints = false` (or toggle **Show key hints** in F2
settings) to leave a single status line there instead; menus and text fields
still name their keys, and **?** lists the playback controls.

`layout = "panes"` arranges the screen as bordered panes with one line per item:
the library and players in a sidebar, one table for whatever is open, and a small
player at the bottom. The table shows the queue until something is opened, and a
wide window keeps the queue beside it. Pressing **b** in the table returns to the
library. Search results have a panel for each kind; where they do not all fit,
one is shown at a time and **Tab** leads to the next. The default is
`layout = "classic"`; **Layout** in F2 settings changes it. Confirmations and
text prompts (such as quit confirmation, delete confirmation, or naming a
playlist) open as centered modal pop-ups by default; set `modal_popups = false`
(or toggle **Modal popups** in F2 settings) to show them inside the browser pane
instead.

`mouse = true`, or **Mouse** in F2 settings, turns on the mouse in both layouts.
It is off by default because selecting text then needs Shift held. A click selects
a row and a click on the selected row does what Enter does, except that a track or
anything else that plays needs a double-click; clicking a speaker or a `panes`
sidebar entry acts on one click. The wheel moves through the list under the
pointer, and changes the volume over the player. **‹ Back** in a pane's heading
leaves it in both layouts, and in `panes` the **Queue** box shows the queue and
hides it again. When `player_buttons = true` (**Player buttons** in F2
settings), both layouts show transport buttons in the player bar. Click the
progress bar to seek, the title or play state to pause or resume, shuffle/repeat
labels to toggle modes, the bottom-right reminders in `classic` (or top boxes in
`panes`) for `/ Search`, `? Help` and `F2 Settings`,
and right-click an item for its menu (in the queue or on the player too).

`source` (or **Music source** in F2 settings) controls how MA-TUI shows which
music provider an item comes from: `"column"` (the default) shows the provider
name in a column in `panes` (falling back to two coloured letters when narrow)
and beside item details in `classic`, `"code"` puts two coloured letters in
front of the title (such as `SP` for Spotify or `QO` for Qobuz, with a `+` when
other providers also have it), and `"off"` hides it. In `panes`, the bottom
border of the focused list spells out all sources of the selected item, and the
player names the playing source ahead of the audio quality in both layouts.

`track_action` sets what Enter and a double-click do with a track, station or
episode: `"menu"` (the default) opens its menu, `"play"` replaces the queue with
it, `"play_from_here"` also queues what follows it in an album or playlist,
`"play_next"` puts it after the current item and `"add_to_queue"` at the end.
**P** and a right-click always open the menu.

`library_hidden` leaves entries out of the library, for example
`["audiobooks", "favorite_radio"]`. **F2** lists them all under **Shown in the
library**.

`[keys]` overrides keyboard shortcuts (only entries that differ from the
defaults are written). Open **F2** settings and press **Ctrl-←/→** (or click
**Shortcuts**) to rebind, add, remove, or reset shortcuts interactively.

`check_updates = true` (the default, toggleable under **Check for updates** in
F2 settings) checks GitHub Releases at most once per day for a newer MA-TUI
version, showing a subtle badge in the UI and a release link on exit when one is
available. Set `check_updates = false` to disable update checks completely.

Select a speaker with Enter, then browse the **Music** pane. Home opens with
**Continue listening**, **Unplayed podcasts**, **Recently added**, **Recently
played**, favorite tracks, albums, artists, playlists and radio, then the
libraries and provider browsing. Enter opens a collection or folder; on a track it
offers **Play now (replace queue)**, **Play next**, or **Add to queue**, naming the
destination speaker. Inside an album or playlist it also offers **Play from here
(replace queue)**, which plays the rest of it too. Its **Start radio** entry replaces the queue with a radio
playlist. Its Library section adds or removes favourites, adds a provider item to
the library, and opens **Add to playlist…** for editable playlists. Press **P** on
an item to open its full playback menu, including album, playlist and podcast
operations or marking an episode or audiobook played. A track's menu also opens
its **Lyrics**, and **Go to** its album or one of its artists. The playing item
has the same entries under **?**, or with a right click on the player. Browsing does not start
playback.

| Key | Action |
| --- | --- |
| Tab / Shift-Tab | Cycle players, queue, music and search panes, and in the `panes` layout the library |
| Up/Down or j/k | Move highlighted row |
| Enter in players | Select a player without starting playback (lists this computer first, then others by name, unavailable last) |
| Space or p | Play/pause selected player's MA queue |
| < / > | Previous / next queue item (n also moves to the next) |
| s / m | Stop / mute selected player |
| z / l | Toggle shuffle / cycle repeat off→all→one |
| + / - | Volume up/down (the server chooses the step) |
| Left / Right | Seek backward/forward 10 seconds |
| ( / ) | Previous / next chapter of the playing audiobook or episode; ( restarts the current chapter after its first few seconds |
| / | Search, starting from the last one; Enter submits, Ctrl-U clears the text, Esc cancels |
| b / F3 | Open music browser (press again to return to library home) |
| Enter in music/search | Open a collection/folder, or open a playable item's menu (see `track_action`) |
| P in music/search | Open the full playback menu for the highlighted item |
| H in an album or playlist | Replace the queue with it, starting at the highlighted track |
| Delete in an editable playlist | Remove the highlighted track from the playlist, after asking |
| J / K in an editable playlist | Move the highlighted track down / up (Music Assistant 2.11) |
| f in music/search | Toggle favourite on the highlighted item |
| i in music/search | Details of a podcast, episode or audiobook: show notes, date, people, links; Esc closes |
| t in details | Read the episode's transcript, when the server has one (Music Assistant 2.11); t again returns to the details |
| End in a transcript | While that episode plays, follow playback again after scrolling by hand |
| L | Lyrics of the playing track; timed lyrics follow playback until you scroll, and End follows again |
| F | Toggle favourite on the now-playing item |
| x in music/search | Select or deselect an available, playable track |
| A in music/search | Choose Replace queue or Add to queue for selected tracks in displayed order |
| a in music/search | Add a playable single item immediately; choose replace/add for an album, playlist or folder |
| N in music/search | Play the highlighted item next |
| Backspace in music | Go back, restoring the previous selection; to the search results if the page was opened from them |
| [ / ] in music | Previous / next library page (100 items per page) |
| o in music | Cycle the library sort |
| Ctrl-F / F5 | Filter a library listing on the server; Enter applies, Esc cancels. On an open page, the queue or the search results, narrow the loaded list as you type; Enter keeps the filter, Esc clears it (F5 works in terminals that keep Ctrl-F) |
| F4 | Focus the queue pane |
| Esc | Leave search, go back in the browser (to the search results if the page was opened from them), or close a menu |
| Enter in queue | Play highlighted existing queue item |
| P in queue | Open the item's menu: play, move, remove, radio, library and lyrics |
| Delete in queue | Remove highlighted item |
| c in queue | Clear the active queue and stop playback |
| Shift-J / Shift-K in queue | Move item down/up |
| ? / F1 | Open playback/player controls |
| F2 | Settings; playback goes on |
| r | Reload the music listing, or refresh player/queue state |
| q / Ctrl-C | Quit and restore terminal; with `confirm_quit = true`, **q** asks first: **y** or Enter quits, **n** or Esc stays |

Press **x** on an available, playable track in Music or Search to toggle its
selection mark; albums, playlists and folders cannot be selected. **A** opens a
two-choice **Replace queue** / **Add to queue** menu for the selected tracks in
displayed order. Selections stay with each Music page across Back and separately
with search results; a new page or submitted search starts fresh, and a
successful Music page reload drops marks for tracks no longer listed.

**a** immediately adds a highlighted available, playable single item by its
own URI (for example, a track). On an album or playlist, **a** instead offers
**Replace queue** / **Add to queue**, sending that URI unchanged for Music
Assistant to expand. For a provider folder, **a** offers the same choices; the
folder is read once without opening it, using its
immediately listed available, playable items in order, not subfolders. An empty
playable folder reports an error. Multi-track replace starts with the first URI
and adds the remaining URIs in order; add queues the URIs in order. Operations
stop on the first failure without undoing earlier changes.

With Queue focused, **c** clears its current queue and stops playback. This
requires an active queue; it never guesses an empty queue ID.

The controls menu covers transport and external sources, mute, power,
individual/group volume, absolute seek, the playing item's chapters, sleep timers, grouping, sound modes,
writable player options, queue shuffle/repeat, autoplay/crossfade,
play/remove/reorder/clear, **Save queue as playlist…**, playback transfer,
audiobook/podcast speed, and media URIs. Entries are grouped under headings and
**/** filters them.

A sleep timer can run for a number of minutes and, on Music Assistant 2.11, stop
at the end of what is playing: the current track, episode or audiobook, or the
current chapter. Now Playing shows a running timer and the time left.

On Music Assistant 2.11 the menu also has **Bookmarks** while an audiobook or
podcast episode plays: add one at the current position, with a name if you like,
go to one, or remove one. Music Assistant keeps them with your user, for the copy
that is playing; it needs the book or podcast to be in your library unless the
provider keeps bookmarks itself.

Search covers tracks, albums, artists, playlists, radio, audiobooks and podcasts
(up to 50 results per type). Album and playlist results open their tracks; artists
open albums and a top-tracks folder. On Music Assistant
2.11 and later, an artist of your library also has **Appears on**: the albums of others
that a track of theirs in your library is on. Provider folders can expose music outside
your saved library.

Controls target the selected player. Group queue ownership is resolved separately
from player volume, and queue edits are rejected if grouping changed the queue
identity that was displayed. Failed mutations are never replayed, and commands
delayed more than three seconds are dropped.

### Spectrum and album art

The spectrum is part of the player whenever local audio is on and the terminal is
tall enough. It is drawn in braille; set `spectrum = "blocks"` for a font without
braille coverage. `"off"` hides it. Set `braille_seek_bar = true` (**Braille seek
bar** in F2 settings) to draw the seek bar with braille dots in either layout.
The bars analyze the audio MA-TUI itself is playing, aligned to
when each sample is scheduled to be emitted — device buffering and acoustic
latency are not measured. A remote speaker's audio never passes through this
computer, so the strip names the playing speaker instead of inventing a display.

Album art sits beside it. `album_art = "auto"` asks the terminal whether it draws
kitty graphics or sixel and falls back to colour half blocks; `kitty`, `sixel` and
`blocks` settle it outright. Run `ma-tui --check-art` to see what your terminal reports.

### Desktop integration

While connected, except in `--demo`, MA-TUI registers
`org.mpris.MediaPlayer2.ma_tui` on the session D-Bus. Media keys, `playerctl` and
the Waybar/Omarchy bar can show the title, artists, album, cover URL, length,
position, status, volume, shuffle and repeat. They can play, pause, stop, move
between queue items, seek, and change volume, shuffle or repeat on the selected
player. `mpris = true` is the default; set it to `false` to disable this
integration. With several copies running, the one that is this computer's speaker
has these controls, and the copy that takes its place gets them too. If none is a
speaker, the first one started has them.

`notifications = false` is the default. Set it to `true` to show a desktop
notification for each new track while playing, replacing the previous one. When
available, notifications include the track's album art sent inline over D-Bus
(working both natively and inside the Flatpak sandbox).

## Themes

To choose your own colors, or have a tool such as matugen write them, create
`~/.config/ma-tui/colors.toml` (or edit them directly under **Colors** in **F2**
Settings):

```toml
background = "#1a1b26"
foreground = "#c0caf5"
accent = "#7aa2f7"
light_foreground = "#565f89" # dim text and borders
selection = "#292e42"        # selected row
```

Any of them can be `"default"` instead (or `"transparent"`, `"none"` or `""`),
which uses the terminal's own color: `background = "default"` lets the terminal's
background show through, transparency and all. Partial files override only the
keys they specify and inherit the rest from Omarchy or the terminal defaults.
Leaving all five **Colors** fields blank in **F2** Settings removes
`~/.config/ma-tui/colors.toml` so Omarchy or the terminal defaults apply again
immediately.

The file wins over any Omarchy theme, and changes show at once. Without it,
MA-TUI rereads Omarchy's `colors.toml` every 500 ms, supporting both the current
`~/.local/state/omarchy/current/theme/` layout and the older
`~/.config/omarchy/current/theme/` one, and keeps the last valid palette while a
theme directory is replaced. No Omarchy files are changed. Native launches honor
`NO_COLOR`; the Flatpak clears inherited `NO_COLOR` so its Omarchy palette remains
visible.

## Build and local install

Use stable Rust, a C compiler, pkg-config and ALSA headers — `base-devel pkgconf
alsa-lib` on Arch, `build-essential pkg-config libasound2-dev` on Debian/Ubuntu.
Login persistence also needs `secret-tool` (`libsecret` / `libsecret-tools`) and a
running Secret Service.

```sh
git clone https://github.com/brdweb/ma-tui.git
cd ma-tui
cargo build --release --locked
install -Dm755 target/release/ma-tui ~/.local/bin/ma-tui
install -Dm644 packaging/ma-tui.desktop ~/.local/share/applications/ma-tui.desktop
ma-tui --demo
```

Ensure `~/.local/bin` is on your desktop PATH. Minimum terminal size is 50×16;
110×30 is recommended. Source builds may include changes not present in the latest
release. Package build instructions are in
[packaging/arch/README.md](packaging/arch/README.md) and
[packaging/flatpak/README.md](packaging/flatpak/README.md).

Checks for a change:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
uv run --with pyte python tests/terminal_smoke.py target/release/ma-tui
uv run --with pyte python tests/connected_smoke.py target/release/ma-tui
uv run --with pyte python tests/settings_smoke.py target/release/ma-tui
```

Python/uv/pyte are test tools, not runtime dependencies. The suite runs against
local HTTP/WebSocket fixtures and null audio output; opt-in tests needing real
audio devices or an unlocked keyring, along with validation evidence, are in
[architecture notes](docs/architecture.md), and packaging gates in
[release checks](docs/releasing.md).

## Known limitations

Historical live validation covered login, browsing, podcast progress, the event
stream, speaker registration and local/remote playback on Music Assistant 2.10.2.
The 2.10.5 candidate also passed authentication, local-speaker registration,
synthetic playback into ALSA null, progress, volume events and queue clearing
against a disposable real 2.10.5 server. With Sendspin 0.4.0, local playback
passed registration, stream start, monitored non-silent output, seek, pause and
resume, volume and mute events, a track change and reconnect after a dropped
socket against disposable 2.11.1 and 2.10.16 servers. Null output does not prove
audible playback, so the maintainer also ran the 1.3.0 code on a PipeWire laptop
with real sound before release and reported it working. Not every device,
provider, acoustic latency or multi-room setup has been tested.

State arrives on Music Assistant's event stream, with polling as a fallback; very
large queues still cost extra requests when their contents change, and the
unplayed-podcast list costs one request per subscribed show, because there is
no request for it across shows. Music Assistant 2.11 filters each show's
finished episodes itself; on 2.10.x each show's whole episode list is read and
filtered here. Output-device changes restart the connection, and runtime
mute and delay changes are not persisted across restarts, nor is the volume
unless `remember_volume` is set.

Album art needs a terminal that draws kitty graphics (kitty, Ghostty) or sixel
(foot) to look sharp — Alacritty has no image protocol at all — and a multiplexer will generally not forward
either.

MA-TUI does not administer users, providers, DSP or the MA server. Only an
audiobook can be started at a chosen chapter (**Chapters…** in its item menu);
Music Assistant 2.10.9 ignores a chapter start for a podcast episode, so an
episode's chapters are reached with ( and ) once it is playing.
Player support varies; server rejections appear as command errors. Playlist
additions finish in the background on the server, and radio uses Music
Assistant's dynamic radio playlists. Prolonged playback, broader hardware and
codec coverage, restart recovery and multi-room synchronization need further
testing.

## Contributing

Bug reports and focused pull requests are welcome. Include the MA-TUI and Music
Assistant versions, Linux distribution, installation method and steps to
reproduce. Do not include tokens, passwords, private server addresses or personal
media data, and run the checks above before opening a pull request.

## License

MA-TUI is licensed under the [MIT License](LICENSE). Third-party dependencies
retain their own licenses; packaged distributions include their notices.
