# Palco

Open-source songbook for musicians, for Android, desktop (Linux, Windows, macOS) and — with a Mac
to build it — iPhone. Chord charts (ChordPro and other chord-over-lyrics text), sets, transpose, capo,
transposing instruments, chord styles, metronome (flashing + click sound), chromatic tuner
(microphone), tone generator, chord diagrams (guitar/ukulele/piano), freehand drawing,
section order (Flow), recycle bin, performance history, backup restore, import from the internet, autoscroll, sticky notes,
on-screen messages, foot-pedal keys, import and export. The layout is made for phone
screens and grows into a two-pane style on tablets and desktops.

Also: sheet music (PDF and images) with half-page turns and repeat links, backing tracks, pad,
drum machine, rehearsal recorder, band link over WiFi (leader and followers), MIDI pedals,
WebDAV cloud sync, computer–tablet sync over WiFi or a USB cable, an AI Studio on the computer (recording → chord chart), a lyrics projector for a TV or second screen, stage mode (one section at a
time, with the projector following along), find and replace, CCLI usage report and settings profiles.

| Song | Library | Stage mode | Settings (French) |
|---|---|---|---|
| ![song](screenshots/song.png) | ![library](screenshots/library.png) | ![stage](screenshots/stage-mode.png) | ![settings](screenshots/settings-french.png) |

## Palco 0.7.3 beta

This edition builds on [Palco 0.3.0](https://github.com/cp1975-byte/palco/tree/86311da).
[Beta downloads](https://github.com/tmalaca/palco/releases) · [Site source](site/index.html)

### Not released yet

These come from the original Palco 0.8.0 to 0.9.0, fitted to this edition (see [ADR 0008](docs/agents/adr/0008-what-comes-from-the-original-0-9.md)).

- **A manual inside the app**, in the four languages, with search: Utilities ▸ Manual, or at the end of Home.
- **Pedals**: a drawing of the pedal, with what each button does. Buttons learn their key, and the actions are the same as in MIDI. Holding the pedal down counts once.
- **Tempo and time signature** change by touching them in the song's header.
- **A song that does not say its key** gets a likely one from its chords.
- **Automatic copy to the cloud**: choose Google Drive, Dropbox, OneDrive or any folder once, and a full copy goes there at most once a day, when something changed.
- **Page view** leaves less blank at the end of a column.
- **Import from the internet** tries once more after a passing error, and a crash of Android's browser no longer closes the app.

### New in the 0.7.3 beta

These come from the original Palco 0.6.0 to 0.7.3, fitted to this edition.

- **Tablature** inside a chart is shown as it was written, with the chords above it and cut to the width of the screen. Style can hide it.
- **Lyrics**: add a song with only its words, or search for them online by title and artist (LRCLIB and 15 lyrics sites). The AI Studio uses the same search.
- **Import from the internet** with one tap on a result. When a site refuses the app, open the page, copy the chart and paste it in the same panel. On Windows the page is read in a small browser window.
- **Pages follow the finger**, scrolling is eased and autoscroll also turns pages. "Reduce motion" turns the movement off.
- **On the computer**: the window comes back where it was, on Windows a chart opened with Palco goes to the window already open, and F11 fills the screen. The screen stays on while a song is open.
- **On Android** the Back button closes one thing at a time, and asks before leaving the stage.
- **Computer and tablet over the USB cable**, for places without Wi-Fi. Recordings now stay on the computer: they are no longer copied to a tablet or phone, by sync or by the cloud.
- **AI Studio**: name your own parts, and add, change or remove chords before the song is created. Words fall on the syllables sung.

The original's Spotify search is not here: it downloads programs on its own (see [ADR 0005](docs/agents/adr/0005-what-comes-from-the-original-0-7.md)).

### New in the 0.5.9 beta

These come from the original Palco 0.5.8 and 0.5.9.

- **Edit with the chords above the words**: the song editor shows each chord on its own line, over its syllable. Chords typed there leave the others over their letters, and only the lines you change are read again. "Chords in [ ]" goes back to the brackets.
- **Choose which sets to import**: when a SongbookPro, OnSong or OpenSong backup has several sets, keep all, some or none. Each keeps its order, and every song stays in the library.

### New in the 0.5.7 beta

These come from the original Palco 0.5.6 and 0.5.7.

- **Touch the key in the song's header** to change it: − and +, and the twelve keys. It does nothing on stage, in rehearsal or while drawing.
- **Undo and redo** in the song editor, in the AI Studio's parts and in its chord check: the arrows, or Ctrl+Z and Ctrl+Y (⌘ on a Mac).
- **AI Studio timeline**: drag a part or its edge and the ones beside it follow, delete a part, zoom with the wheel or the magnifiers. Marking a chorus changes only that stretch, and the places where it seems to come back are offered.
- **Chord check with the recording**: click the wave to play from there, with the sung word lit. Touching a chord plays from just before it, and the space bar plays and pauses.
- **Tidier charts**: chord rounds that repeat exactly are written once with their count (`[Am] [F] [Dm] [G] x4`), and chords between sung lines keep a line of their own.

### New in the 0.5.5 beta

These come from [the original Palco 0.4.0 to 0.5.5](https://github.com/cp1975-byte/palco), fitted to this edition.

- **Computer and tablet** (Utilities): the same songs, sets and attachments on both over the Wi-Fi, without a cloud. On the computer turn on "Let other devices sync with this one", which is off at first, and type its 6-digit code on the tablet. A song changed on both sides keeps the computer's version, and the other goes to the recycle bin. The connection is not encrypted: use a network you trust. Both devices need this edition.
- **AI Studio** (Mac and Windows): turns an MP3 or WAV into a chord chart, on the computer itself. Before the song is created, drag each chord to its syllable. The first use downloads three models, some 650 MB. A link works only if yt-dlp is installed on the computer; Palco does not download programs.
- **Backups in one file** for Google Drive, Dropbox or any folder: songs, sets, sheets and tracks, without passwords. Restore ▸ "from a file" brings it back.
- **OnSong backups** (`.backup`) bring their sets and books too.
- **Move chords by dragging them** in the song editor, with the mouse or a finger: tap a letter to put a chord there, or a chord to change or delete it.
- **Sets**: pick songs folder by folder, and use a song's menu (hold it, or right-click) to edit it, mark it as favourite or add it to other sets and folders. A wrench in the top bar, where there is room for it, edits the open song.
- **Send to Cifra Club** (Share): copies the chart with the chords above the lyrics and opens the site's page, to paste it there.
- **Sharps or flats**: keep the chords as written, or show them all with flats or all with sharps.
- **Choose the language** the first time the app opens.

### Home, rehearsal and concert

| Home | Rehearsal | Concert |
|---|---|---|
| ![Home](screenshots/home.png) | ![Rehearsal](screenshots/rehearsal.png) | ![Concert](screenshots/concert.png) |

- Home shows the next dated set or a selected set. Prepare checks keys, durations and local attachment availability. Tap the amber mark in the reader to return. You can also start on your last song.
- Go on stage hides editing controls. Use the arrows or pedals to move through sections. Tap On stage and confirm Exit to leave. This view shows words and chords only: drawings and sticky notes stay in the normal view.
- Rehearse holds the selected section and repeats a metronome cycle for a chosen number of bars. Adjust the click in 5 BPM steps. This does not stretch an audio recording.
- Search combines accent-insensitive terms with a key (`#G`) or chord (`[Am]`). The editor keeps up to ten text revisions per song on this device. They are left out of cloud sync and exports, but Android's own backup of the app includes them. Select a version before typing, review it and save to restore.
- On a trusted Wi-Fi network, scan the leader's QR with an Android camera that supports custom links. Start with Palco closed, then confirm Follow. You can also paste the link in the address field. Band traffic is neither authenticated nor encrypted.
- The Android beta is ARM64 only. The beta uses separate data. Export before reinstalling, especially on Android where test keys can change. Mac builds are ad hoc signed and not notarized. Windows builds are unsigned portable archives.

For a headless Mac without Metal access, set `PALCO_CPU=1` when running the checks. The CPU test renderer uses the same clipped triangles and font atlas as the app. CI also runs WGPU on Linux. See [the workflow](.github/workflows/check.yml) for packaging and prerelease drafts.

## What's new

### Also in the 0.4.0 beta

- **New look, lit like a stage**: a dark page with amber chords, bold titles and a soft light in the colour of the song's key. Keys that are neighbours on the circle of fifths get neighbouring colours, also on the key tiles of the song list. The light page is still in Style ▸ Display (turn "Low light mode" off); new installations start dark, existing ones keep their choice.
- **Nothing covers the words**: the four round buttons moved into the bottom bar, or into a small pill with its own strip of the page.
- **The metronome** lights one lamp per beat and the page breathes with it. Pages, menus and switches move briefly; Style ▸ Display ▸ "Reduce motion" turns that off.
- **Android: the cloud password** is kept out of the phone's automatic backup.
- **Band link**: a follower with bad Wi-Fi no longer slows down the leader's screen, or the other followers.
- **The cloud password** is only sent to the server it was typed for. If you sync when the app opens, press "Sync" once by hand after this update.
- **The library is never written over when it cannot be read**: a damaged file is put aside, the last good copy is recovered and the app says so. Backups keep the one before.
- **Cloud sync follows edits and deletions** of songs and sets. If both devices changed the same one, both versions are kept. Update every device before syncing.
- **The cloud password** is no longer sent inside settings profiles or saved in backups.
- **Band link**: followers play in the leader's key, and messages are not lost on slow networks.
- **Import from the internet** gets past refusals in every language, not only in Portuguese.

### 0.3.0

- **Stage mode works on every song**: songs with no section names now change stanza by stanza, and the lines before the first name are split the same way.
- **Each part is shown whole**: a part always has at least four lines (short stanzas are joined), and the text shrinks as needed so nothing is cut off.
- **Text size button**: a magnifier in the top bar with A− / A+, a slider and "reset to 100%"; pinching with two fingers on the song does the same. Each song remembers its own size.
- **Modern typeface**: the app now uses Inter; the older look is still in Style ▸ Text ▸ Typeface ("Classic").
- **More section names understood**: "Refrão", "refrão 1", "Verso 3", "1ª Estrofe", "Pré-Refrão", "Refrão Final", "[Chorus]", `{c: Ponte}`, V1/C2 and many more, with or without a colon, in Portuguese, English, Spanish and French.

### 0.2.0

- **Import from other songbook apps**: SongbookPro backups (`.sbp`, `.sbpbackup`) with their
  sets, band folders, keys, per-set keys and transposition; ChordPro files with several songs;
  OpenSong songs, sets and `.osb` backups; OnSong files; ZIPs of song files. Several files can be
  picked at once.
- **PDF songbooks become songs**: each song in a PDF is found and added in order, with title,
  artist, key, capo, tempo, sections, lyrics and chords over the right syllables. Scanned PDFs
  and music notation stay as sheet music.
- **Set from an import**: when two or more songs come in, the app asks whether to make a set of
  them in that order, and what to call it.
- **View-mode button** in the top bar: scroll, pages, stage (one section at a time) or the
  song's sheet music.
- **Set in use** shown by name in the bottom bar (tap it to see the set).
- **Each set keeps its own key**: changing the key while a set is in use changes it in that set
  only; the song and the other sets keep theirs.
- "Import files" is also in the Add songs screen.

### 0.1.0

First release: chord charts, sets and folders, transpose and capo, metronome, tuner, sheet
music, backing tracks, band link, projector, stage mode and four interface languages.

## Importing

Songs ▸ import (or Utilities ▸ import folder) takes files from other songbook apps and turns
each song into a new song: ChordPro (`.cho`, `.chordpro`, `.chopro`, `.pro`, several songs per
file), OnSong (`.onsong`), OpenSong songs, sets and `.osb` backups, SongbookPro backups
(`.sbp`, `.sbpbackup`, with their sets and folders), ZIPs of song files and Palco packages.
A PDF songbook is read song by song — title, artist, key, capo, tempo, sections, lyrics and the
chords placed over the right syllables — and each song is added in order. Scanned PDFs and
music notation stay as sheet music.

## Languages

The app opens in English. Utilities (gear button) ▸ Language switches between English,
Português (Portugal), Français and Español. All interface text lives in
`src/i18n/strings.tsv` — one line per text: Portuguese (as written in the code), English,
French, Spanish, separated by tabs. To add a language, add a column there and its name to
`LANGUAGES` in `src/i18n.rs`. In the code, `tr("…")` translates a text and `crate::tf!("…{n}…")`
translates a `format!` template.

## License

MIT — see `LICENSE`. Palco is an independent project, not affiliated with any other songbook app;
it reads common file formats (ChordPro, `.onsong` text, OpenSong songs) so libraries can be brought over.

## Checks

    scripts/check.sh                                       # lint, tests and every screen, with no window
    PALCO_SHOTS=/tmp/shots cargo test --test smoke         # the same screens as PNG files
    git config core.hooksPath .githooks                    # run the fast part before each commit

Rules for changes are in `CODING_STANDARDS.md`, known traps in `docs/TRAPS.md`, what was checked in 0.7.3-beta.1 and fixed after it in `docs/audit-0.7.3-beta.1.md` and decisions in `docs/agents/adr/`.

## Desktop

    cargo build
    ./target/debug/palco                         # normal start
    ./target/debug/palco --screenshot out.png    # draw ~120 frames, save the window, exit
    PALCO_LANG=fr ./target/debug/palco           # start in another language (en, pt, fr, es)
    ./target/debug/palco --open songs            # start on a screen (songs, sets, style, playback, tuner, diagrams,
                                                 # tones, trash, history, flow, restore, web, drawing, folder, folderpick, bandset, ...)
                                                 # groups, artist, files, band, midi, cloud, projector,
                                                 # replace, usage, cavaquinho, solfege, profiles,
                                                 # lyricsonly, chordsonly, sectioncolors, tunerguitar, stage, stage2;
                                                 # with --screenshot also: page2, fitpage, sheet, sheethalf
                                                 # (sheet/sheethalf print the current song to PDF and show it as sheet music)

Songs are stored under `com.tmalaca.palco/library.json` in the user data directory. Desktop exports go to `Documents/Palco Beta`.

## Android

Build the Rust library using the Android NDK, then run `scripts/apk.sh arm64-v8a` with Android SDK 36. The packaging script bundles the native library with the beta manifest and verifies the APK signature and alignment. The default key is temporary and for testing only. Supply PALCO_KEYSTORE and PALCO_KEY_PASS from a secure environment for repeatable test updates.

The Java helpers are under `android/java/org/palco/app`. The app loads `android/palco-ime.dex` in memory. Rebuild that file with `android/build-dex.sh` after changing those helpers.

The tuner needs the microphone permission (declared in the manifest; allow it in the
phone's app settings if it is not asked for).

## Computer: AI Studio and sync

The AI Studio is in the Mac and Windows packages. To build it, add `--features studio`: it needs cmake,
a C++ compiler and libclang (`LIBCLANG_PATH`). On first use it downloads three models (about 650 MB), checked by
SHA-256, into `modelos` in the app's data folder: MDX-Net "Voc_FT" (voice separation) and ChordMini BTC (chords), both
run with ONNX Runtime, and Whisper large-v3-turbo (words, run with whisper.cpp). Everything then works offline, on the processor.
`PALCO_TIMES=1` prints how long each stage takes. Links are fetched with
[yt-dlp](https://github.com/yt-dlp/yt-dlp), if it is installed on the computer (YouTube also needs Deno or Node).
Palco downloads no programs. Only use recordings you have the right to use.

    ./target/release/palco --analyse song.mp3 [models folder] [language]   # chart without the window, once the models are there

`--features gpu` runs the Studio on the graphics card (Vulkan and WebGPU). It needs the Vulkan SDK, and is
neither tested here nor in the packages.

Sync between devices: when the person turns it on, the computer listens on TCP port 48735 and announces itself on
UDP 48730 (the same beacon port as the band link). The rules are in [ADR 0004](docs/agents/adr/0004-devices-join-by-the-cloud-rules.md).

## Linux sound

The desktop build needs the ALSA development package (`sudo apt install libasound2-dev pkg-config`
on Debian/Ubuntu).

## iPhone

egui runs on iOS through winit, but packaging an iPhone app needs a Mac with Xcode
(`rustup target add aarch64-apple-ios`, then a tool such as `xbuild` or an Xcode wrapper project).
Not built here (no Mac available). Audio uses CoreAudio on iOS through the same sound code.

Live check of the internet import (needs network): `cargo test --lib live_ -- --ignored --nocapture`.

## Credits

- AI Studio: [whisper.cpp](https://github.com/ggerganov/whisper.cpp) (MIT) with OpenAI Whisper weights (MIT); [ONNX Runtime](https://github.com/microsoft/onnxruntime) (MIT); the MDX-Net vocal model from [Ultimate Vocal Remover](https://github.com/Anjok07/ultimatevocalremovergui) (MIT); the chord model from [ChordMini](https://github.com/ptnghia-j/ChordMini) (MIT).
- Backups from other apps are read with [SQLite](https://sqlite.org) (public domain) through [rusqlite](https://github.com/rusqlite/rusqlite) (MIT).
- [Inter](https://github.com/rsms/inter) typeface by The Inter Project Authors, under the SIL Open Font License 1.1 (`assets/fonts/Inter-LICENSE.txt`).
- [Bricolage Grotesque](https://github.com/ateliertriay/bricolage) typeface by The Bricolage Grotesque Project Authors, under the SIL Open Font License 1.1 (`assets/fonts/BricolageGrotesque-LICENSE.txt`).
