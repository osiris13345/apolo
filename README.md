# APOLO — a customizable music player in Rust

**Version 2.3.0 «Deimos»**.

*Leer en español: [README.es.md](README.es.md).*

## Links

- **Repository**: <https://github.com/osiris13345/apolo>
- **Website**: <https://osiris13345.github.io/apolo/>
- **Downloads (release v2.3.0)**:
  <https://github.com/osiris13345/apolo/releases/tag/v2.3.0-deimos>

The website detects your system and offers the right file; the release includes
the Windows installer (recommended), the standalone executable, the AppImage
and the Linux tar.gz.

APOLO is a desktop music player written in Rust, built on:

- **egui / eframe** — immediate-mode GUI, easy to restyle.
- **rodio** — audio output.
- **symphonia** — MP3, OGG/Vorbis, FLAC, WAV and AAC decoding.
- **lofty** — metadata and embedded cover art.
- **mpris-server / zbus** — desktop integration over D-Bus (MPRIS, Linux/Unix
  only).

## Features

- **Local library**: albums, artists, playlists, favorites, listening history
  and statistics.
- **YouTube Music**: search, download and play tracks through
  [yt-dlp](https://github.com/yt-dlp/yt-dlp), with playlists and albums import.
- **Audio**: 10-band equalizer with presets, crossfade, volume normalization
  (ReplayGain) and sleep timer.
- **Lyrics**: synchronized `.lrc` lyrics, with online lookup on
  [LRCLIB](https://lrclib.net).
- **Discord Rich Presence**: shows the current song on your Discord profile.
- **Themes**: dark, light, OLED, sepia and midnight, seven accent colors, three
  densities, and custom themes taken from a photo. Background image, GIF or
  video.
- **Desktop integration**: MPRIS (Linux), system tray icon, media keys and
  global shortcuts.
- **Two languages**: English and Spanish. Choose the language in
  **Appearance → Idioma / Language**; by default it follows the system locale.

## Build and run

```bash
cd reproductor-music/Rust
cargo run
```

## Windows

The recommended way is the installer from release v2.3.0
(`APOLO-2.3.0-windows-x86_64-setup.exe`), for **Windows 10 or later, 64-bit**.
Download it from
<https://github.com/osiris13345/apolo/releases/tag/v2.3.0-deimos> or from the
website. It installs per user (no administrator rights), creates the Start menu
shortcut and optionally the desktop one, and bundles **yt-dlp**, **ffmpeg** and
**ffprobe**, so YouTube Music works without installing anything else or having
Python. It also leaves an uninstaller in **Settings → Apps**.

Windows may warn about an «unknown publisher» (SmartScreen) because the
installer is not signed; use **More info → Run anyway**.

- **`dist/APOLO-2.3.0-windows-x86_64-setup.exe`** — **recommended**. Installs
  APOLO, **yt-dlp**, **ffmpeg** and **ffprobe**, Start menu and desktop
  shortcuts, and an uninstaller in **Settings → Apps**. No admin rights needed.
- **`dist/APOLO-2.3.0-x86_64.exe`** — the program alone, for machines that
  already have `ffmpeg.exe` on the `PATH` or next to the `.exe`. Without ffmpeg
  local music plays, but **YouTube Music fails** to convert the audio; in that
  case the **Download yt-dlp** button fetches `yt-dlp.exe` into
  `%LOCALAPPDATA%\music-player\bin`.

Data, settings and downloaded YouTube tracks live in `%APPDATA%\music-player`
(tracks in `yt`). To build from Linux: `rustup target add
x86_64-pc-windows-gnu`, install `gcc-mingw-w64-x86-64`, and run
`cargo build --release --target x86_64-pc-windows-gnu`. The installer is built
with Inno Setup 7 and `windows/installer.iss`; run `windows/fetch-deps.sh` to
download the dependencies bundled into `dist/windows-deps`.

## Linux

Download `dist/APOLO-2.3.0-x86_64.AppImage`, make it executable and open it: it
needs nothing else installed. If the system has no FUSE, start it with
`APPIMAGE_EXTRACT_AND_RUN=1`.

The alternative is `dist/APOLO-2.3.0-linux-x86_64.tar.gz`: it contains the
binary, the icon and the `.desktop` file. Extract it and run `./music-player`,
or install it with the commands in «Install with icon».

Both the AppImage and the tar contain only APOLO: for YouTube Music you need
`yt-dlp` and `ffmpeg` on the system (the **Download yt-dlp** button installs
APOLO's own copy without sudo).

### Install with icon

```bash
cd reproductor-music/Rust && cargo build --release
install -Dm755 target/release/music-player ~/.local/bin/music-player
install -Dm644 dist/apolo.png ~/.local/share/icons/hicolor/256x256/apps/apolo.png
install -Dm644 dist/apolo.desktop ~/.local/share/applications/apolo.desktop
update-desktop-database ~/.local/share/applications 2>/dev/null || true
```

## Using APOLO

The window has four areas: a **top bar** with the search field and the theme
toggle, a **side panel** with navigation and playlists, a **central area** with
the cover header and the track list, and a **bottom bar** with cover, playback
controls, progress and volume.

- **Home**: a dashboard of cards — *Continue listening*, *Recently added*,
  *Most played*, *Your playlists*, *Albums*, *Artists*, *Statistics*, *Current
  queue* and a *Quick search* for YouTube Music. **Customize** shows, hides,
  reorders and resizes the cards; everything is saved in `settings.txt`.
- **History**: the latest plays with their time, saved in `history.txt`.
- **Library**: every saved song with thumbnail, artist, album and duration. The
  search field filters instantly by title, artist or album, ignoring accents and
  case («cancion» finds «Canción»), and also filters Albums, Artists, playlists
  and the queue. Click a row to play it; **+** adds it to the selected playlist.
- **Now playing**: click the cover in the bottom bar to open a view with the big
  cover, title, artist, album and synchronized lyrics. The background is a
  gradient in the dominant cover color. The bottom bar stays visible. A side
  queue shows the upcoming tracks; *Queue* / *Hide queue* toggles it (saved in
  `settings.txt`), and **♡ Favorite** toggles the favorite flag. `F11` toggles
  full screen; `Esc` leaves full screen first and then closes the view.
- **Playlists**: create them from *New playlist…* in the side panel, open them
  with a click, delete them with the trash icon.
- **Albums** and **Artists**: grouped covers; open one to see its tracks and
  play the whole group.
- **Queue**: drag rows to reorder them; each row has a button to pin it as next,
  ↑, ↓ and ✕. The track context menu (right click in Library and playlists)
  offers *Play next* and *Add to end of queue*. From here you can save the queue
  as `.m3u` or add the tracks of an M3U list. Queue, track, second and playback
  state are saved automatically.
- **Multi-selection**: in Library, Albums and Artists, `Ctrl+click` marks tracks
  and `Shift+click` marks a range; the bar that appears lets you play them, add
  them to the open playlist or remove them from the library (files are not
  deleted).
- **Sleep timer**: the clock in the bottom bar stops the music after 5, 10, 15,
  30, 45, 60 or 90 minutes, with a countdown; the volume fades out over the last
  8 seconds.
- **Watched folders**: add folders with **Watch** in *More* (side panel). APOLO
  scans them on start and every 30 seconds and adds anything new. *Include
  subfolders* decides whether the scan goes into subfolders. Remove stops
  watching without deleting anything from the library.
- **Backup**: in *More*, export the library, playlists, queue, settings, audio
  settings, favorites, statistics, history and lyrics to a `.zip`, and import
  it back (with confirmation) on another machine or after a reinstall.
- **Automatic cover art**: the tag editor has *Find cover art*, and *More* has
  *Find missing cover art*. They search by title and artist on the public
  [iTunes Search API](https://itunes.apple.com) and save the image as
  `<track>.jpg` next to the file. They only fill tracks without cover art.
- **Lyrics**: *View lyrics* in the row menu (right click). A `.lrc` or `.txt`
  file next to the track, or lyrics in the tags, are used first; otherwise
  APOLO looks them up on [LRCLIB](https://lrclib.net) and caches them in
  `lyrics/` inside the data folder. Synchronized lyrics highlight the current
  line and scroll automatically.
- **YouTube Music**: search field, link importer and results; clicking a result
  downloads it (with cover art) and starts playing. Imports of playlists,
  albums and songs download up to 3 tracks at a time and appear in order.
- **Controls**: previous, play/pause, next, stop, repeat (off → all → one),
  shuffle and volume. The progress bar seeks inside the track. The equalizer
  icon in the bottom bar opens the audio window.
- **System tray**: APOLO places a tray icon with a menu: *Show APOLO*,
  *Previous*, *Play* or *Pause*, *Next* and *Quit*. On Linux it uses
  StatusNotifierItem over D-Bus.
- **Keys**: media keys work even when the window is not focused. With the
  window focused: `Space` play/pause, `Ctrl+←`/`Ctrl+→` previous/next track,
  `Ctrl+↑`/`Ctrl+↓` volume, `Ctrl+F` focus the search field; `←`/`→` seek 5 s
  (`Shift`: 30 s), `S` shuffle, `R` repeat mode, `T` light/dark theme, `F11`
  full screen, `1`–`6` open Home, Library, Albums, Artists, Queue and History,
  and `Esc` leaves full screen or closes the Now playing view, the audio window
  and the shortcuts window.
- The library, playlists, queue and audio settings are stored in
  `~/.local/share/music-player/` (`library.txt`, `playlists.txt`, `queue.txt`,
  `audio.txt`) and restored when the app opens.

## Resume session

When APOLO opens, the saved queue comes back at the same track and second where
you left it, but **paused**: nothing plays until you press play. The progress
bar already shows that position, and play continues from there.

## MPRIS (desktop control)

Linux/Unix only: Windows has no D-Bus and this section does not apply.

APOLO registers on the session bus as `org.mpris.MediaPlayer2.apolo`, so it
appears in sound panels, lock screens, Bluetooth headphones and desktop media
controls. It publishes title, artist, album, duration, position, state, volume,
shuffle and repeat mode, and responds to play/pause/stop, next/previous, seek,
volume, shuffle, repeat and quit. Without a session bus the app runs without
MPRIS. Example with `playerctl`:

```bash
playerctl --player=apolo status
playerctl --player=apolo play-pause
playerctl --player=apolo next
```

## Equalizer and crossfade

The equalizer button in the bottom bar opens the **Audio** window:

- **Equalizer**: 10 bands (31 Hz, 62 Hz, 125 Hz, 250 Hz, 500 Hz, 1 kHz, 2 kHz,
  4 kHz, 8 kHz and 16 kHz) with biquad filters and the presets *Flat*, *Bass*,
  *Vocal* and *Rock*. It starts off, so the sound is exactly the file's sound.
  Type a name and press **Save preset**; custom presets appear in the list and
  are removed with ✕. They are stored in `audio.txt` (`preset=Name|x,x,…`).
- **Crossfade**: 0 to 12 seconds between tracks; 0 means off. During the fade
  the ending track and the next one in the queue are mixed without cuts.
- **Volume normalization**: with **Equalize volume between tracks** on, each
  track plays with the gain from its ReplayGain tag, so there are no volume
  jumps between songs. It starts off and is stored as `normalize=on` in
  `audio.txt`. Tracks without a tag sound the same as before.

## Appearance

At the top right are the two look buttons: the sun toggles light and dark
themes, and the palette opens the **Appearance** window.

- **Base themes**: *Dark*, *Light*, *OLED* (pure black), *Sepia* (warm paper)
  and *Midnight* (deep blue).
- **Accent**: seven colors with their harmonic partner (violet, cyan, mint,
  amber, coral, blue and magenta).
- **Density**: *Compact*, *Normal* or *Wide*.
- **Interface scale**: 90 % to 150 %.
- **Language**: *Español* or *English*. By default it follows the system
  locale.
- **Motion**: reduce animations.
- **Background photo**, GIF or short video, custom themes from a photo,
  Discord status and **Keyboard shortcuts (F1)**.

Everything applies instantly and is saved in
`~/.local/share/music-player/settings.txt`:

```
theme=midnight
accent=1
density=wide
lang=en
window=120,80,1100,720
```

`window` remembers position and size (`x,y,width,height`). Delete the file to go
back to the default look.

## Error log

Notices shown in the side panel are also copied to `errores.log`, with a UTC
date and time, in the data folder (`~/.local/share/music-player/errores.log` on
Linux, `%APPDATA%\music-player\errores.log` on Windows). At 512 KB it rotates
to `errores.log.1`, and panics are recorded with their message and location.

## YouTube Music

The **YouTube Music** section searches with [yt-dlp](https://github.com/yt-dlp/yt-dlp)
(it uses the system `yt-dlp` or its own copy; `ffmpeg` must be installed) and
plays the selected result. The first time a track plays it is downloaded to
`~/.local/share/music-player/yt` in m4a (AAC); after that it is stored and
supports seeking and automatic track change like any local file. That folder is
not the system cache: cache cleaners do not remove the tracks.

With **Import** you can paste the URL of a playlist, album or song (up to 100
tracks): the link is resolved, up to 3 tracks download at a time in the
background and they join the queue in list order while `Importing 3/12…` is
shown. **Cancel** stops the import: no new downloads start and already
downloaded tracks are kept.

> YouTube Music has no public API: this integration uses yt-dlp, goes against
> YouTube's Terms of Service and may stop working if YouTube changes something.
> Use it only with content you have the right to listen to.

### yt-dlp up to date without sudo

YouTube changes often and leaves yt-dlp behind. APOLO can use its own copy in
`~/.local/share/music-player/bin/yt-dlp` (`%LOCALAPPDATA%\music-player\bin\yt-dlp.exe`
on Windows), fetched with **Download yt-dlp** from the YouTube section (no
sudo), and prefers it over the system one. Once a day it checks for a new
version with `yt-dlp -U`; the **Update** button forces it. If a search or
download fails with a typical old-version error, it updates the copy and retries
once. The system copy is never touched.

## Discord (Rich Presence)

Shows on your Discord profile which track is playing and for how long. The
official build already includes a client id, so nothing needs to be configured:
just enable **Settings → Activity → Display current activity** in Discord. To
use your own Discord application, create a free application at
<https://discord.com/developers/applications>, copy its **Application ID** and
set it in `DISCORD_CLIENT_ID`, `~/.config/music-player/discord_client_id`
(Linux) or `%APPDATA%\music-player\discord_client_id` (Windows); or build with
`APOLO_DISCORD_CLIENT_ID=… cargo build --release`. If Discord is closed the app
keeps working and retries every 15 seconds.

## Check without a window

```bash
cargo run -- --check
```

Loads `music/`, decodes every track, verifies seeking and plays the queue from
start to end, checking automatic track change, crossfade, queue persistence,
accent-insensitive search, the equalizer, appearance settings, `.lrc` parsing,
ReplayGain, error log writing, a test MPRIS player, import cancellation, the
side queue, watched folders, 10-band equalizer presets, iTunes cover art and
backup export/import. It also reports the version and source of `yt-dlp` and
searches YouTube Music when yt-dlp is installed. It exits with code 1 on
failure.

## Customization

The final palette comes from `CustomTheme` (`background`, `surface`,
`card_background`, `text`, `text_secondary`, `accent`, `accent_secondary`,
`cover_fallback`, `cover_size`, `row_height`, `spacing`). Base themes are in
`ThemeKind`, accents in `ACCENTS`, densities in `Density::metrics()`;
`theme_from(kind, accent, density)` combines them. Strings live in
`src/i18n.rs` (Spanish is the source language; English is looked up there).

## Notes

- Formats are decoded in memory before playing: very long tracks take a moment
  to start and seeking re-decodes from the beginning.
- WMA files appear in the scanner but symphonia does not decode them.
