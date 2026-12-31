# Palco

**English** · [Português (Portugal)](README.pt-PT.md) · [Español](README.es.md)

Open-source songbook for musicians, for Android and desktop (Linux, Windows).
Chord charts (ChordPro and other chord-over-lyrics text), sets, transpose, capo,
transposing instruments, chord styles, metronome (flashing + click sound), chromatic tuner
(microphone), tone generator, chord diagrams (guitar/ukulele/piano), freehand drawing,
section order (Flow), recycle bin, performance history, backup restore, import from the internet, autoscroll, sticky notes,
on-screen messages, foot-pedal keys, import and export. The layout is made for phone
screens and grows into a two-pane style on tablets and desktops.

Also: sheet music (PDF and images) with half-page turns and repeat links, backing tracks, pad,
drum machine, rehearsal recorder, band link over WiFi (leader and followers), MIDI pedals,
WebDAV cloud sync, computer–tablet sync over WiFi, an AI Studio on the computer (recording → chord chart, with the chords checked by dragging them), a lyrics projector for a TV or second screen, stage mode (one section at a
time, with the projector following along), find and replace, CCLI usage report and settings profiles.

A manual inside the app explains everything it does: Palco offers it on first start, and it stays in More ▸ Settings ▸ Manual.

| Song | Library | Stage mode | Settings (French) |
|---|---|---|---|
| ![song](screenshots/song.png) | ![library](screenshots/library.png) | ![stage](screenshots/stage-mode.png) | ![settings](screenshots/settings-french.png) |

Download from the Releases page: the Android app (APK); for Linux the `.deb` (Ubuntu, Debian, Mint, Pop!_OS), `.rpm` (Fedora, openSUSE), `.AppImage` (any distribution: make it executable and open it), the Arch package or the `.tar.gz` (unpack, run `./install.sh`) — distributions from 2024 on; for Windows the `-setup.exe` installer.

## What's new

### 0.9.0

- **A manual inside the app**: 18 chapters explain, step by step, everything Palco does. It is offered the first time the app opens, right after the language, and stays in More ▸ Settings ▸ Manual, with a search. In Portuguese, English, French and Spanish.
- **A new icon**: a tablet with music notes.

### 0.8.1

- **Tidier top bar**: all the icons are on the left, and the battery and the time are on the right, with their numbers the same size.
- **Page-turning pedals**: keeping the pedal (or a key) pressed now moves only one page or one song. Before, it could skip songs. The projector window follows the same rule.
- **Pedal name**: the pedal page shows the name of the connected pedal without extra words.

### 0.8.0

- **A new look**: midnight blue and amber, with Palco's own icons, a side bar on the computer and a bottom bar on the tablet. The page keeps the space for the song, and the colours and the bar can be changed in Style.
- **The song at the top**: a large title, with the BPM, the time signature and the key always in sight. Tap any of them to change it. When a song has no key written, the app works it out from the chords.
- **Next song, clock and battery**: in a set, the top bar always shows the next song, or "End" on the last one, and the icon bar shows the time and the battery.
- **Automatic backup**: choose a folder, such as Dropbox on the computer or Google Drive on the tablet, and Palco keeps a backup there by itself. You can also save one whenever you want and restore it from the same place.
- **Page-turning pedals**: the page shows a drawing of your pedal model, and each trigger lights up once it has an action.
- **Cifra Club**: finding and importing chord charts works again. If the tablet's own browser gets stuck, Palco opens again by itself and finishes the import.
- **Utilities in sections**: this song, add, tools, connections, library and settings, each in its own place.

### 0.7.3

- **Lyrics-only songs**: when adding songs, on the computer and on the tablet, you can now add just the lyrics, without chords.
- **AI Studio, lyrics from the internet**: when the YouTube video or the Spotify track brings no lyrics, the app searches for them online, in many sources at the same time, and you can check them before using them.
- **AI Studio, add and remove chords**: where you drag the chords onto the right syllable, you can now also add a chord, change it or remove it before creating the song.
- **No more pages with only the title**: the name and the author stay together with the start of the chart.
- **Spotify search**: when the site stumbles, the app tries again by itself.

### 0.7.2

- **Recordings stay on the computer**: syncing (WiFi or USB cable) and the cloud still bring charts, sets, PDFs and images to the tablet or phone, but no longer the audio files. The computer keeps its recordings even when the chart is changed on the tablet.
- **Linux packages complete**: the `.deb`, `.rpm` and Arch packages now bring everything the app needs, including what importing chord charts from the web uses.

### 0.7.1

- **Files from the computer on the tablet**: sheet music, PDFs and audio attached on a Windows computer now open on the tablet after syncing, restoring a backup or using the cloud. If they were missing, sync once more.
- **Sheet music appears by itself** once its file arrives, without restarting; when the file is not on the device, the page says so.
- **Devices found on the WiFi**: a Windows computer with several network cards is now found by itself, and the list drops the devices that have gone.
- **Sync over the USB cable**: without WiFi, the tablet and the computer now sync through the USB cable. Plug it in, tap «Turn on the USB cable» in Utilities › Computer and tablet, turn on USB tethering and choose the computer marked «USB cable».
- **Battery**: the metronome and the note generator let go of the sound once stopped, and a page that cannot be shown no longer keeps the screen working.
- **Restoring on a phone or tablet**: files are chosen with the system's own picker, instead of a folder nobody could reach; backups saved on Android keep the `.palcobackup` name, so the computer finds them too; symbols and arrows that showed as empty squares are fixed.

### 0.7.0

- **One tap from search to song**: searching online lists the charts found on every site; tapping one on Cifra Club brings it straight into the app, without a browser. On the computer too (Windows), with the site's ads and trackers blocked.
- **Spotify in the AI Studio** (computer): search Spotify by song, artist or link and tap a track; its audio is fetched with spotDL (which finds the same song on YouTube) and analysed like any other recording.
- **Tablature**: the tab lines of an imported chart are kept, on the page and in the PDF, with the chords above; Style ▸ "Show tablature" hides them. Transposing changes the chords, not the tab, and the page says so. Opening a chart or backup with Palco hands it to the window already open.
- **Windows**: the graphics card is used by default; choosing files and saving PDFs, images, charts, lists and backups opens the system's own window; printing opens the PDF ready to print; the screen stays on with a song open; the battery is shown; F11 is full screen; the window comes back where it was; PDFs, images and chart files can be dropped on it.
- **Smoother**: panels, pages and scrolling move without jumps on the phone and the computer.
- **YouTube links that failed**: audio downloads in the AI Studio try again by themselves when YouTube refuses, and keep the download program up to date.
- **Android, only this time**: this APK is signed with a new key, so Android does not install it over an older Palco. First save a backup ("Save a backup to Google Drive, Dropbox…"), uninstall the old app, install this one and restore the backup from the file.

### 0.6.0

- **New parts with your own names** in the AI Studio: "+ New part" marks two bars from where you are; besides the usual kinds, type a name ("Interlude", "Rap"…) and mark it. Each name gets its own colour and is the heading in the chart.
- **Better chorus, pre-chorus and bridge**: the AI Studio now uses what repeats in the words and in the chord sequence to tell the chorus from the lines that lead into it (pre-chorus) and the ones that come after it (bridge).
- **Chords on time**: with the ChordMini model, chords are no longer pulled onto bar lines, which made some change a chord early.
- **Words on the sung syllables**: each word starts on the syllable heard in the separated voice; lyric words that were not heard go where the voice sings them.
- **Lyrics that give the chorus once**: lyrics from a video's description (or pasted) that write each chorus only once are now laid over every time it is sung, misheard lines get the right words, and lines the lyrics lack stay as heard. Lyrics with part names ("Chorus:") keep those parts.

### 0.5.9

- **Choose which sets to import**: when a backup (SongbookPro, OnSong, OpenSong) has several sets, a window lists them all ticked, with their first songs; import them all, only the ones you tick, or none. Each set keeps its songs in the order they had, and every song stays in the library.

### 0.5.8

- **Edit with the chords above the words**: the song editor shows the chords on their own line over each syllable, without brackets, like a usual chart. Only the lines you change are read again, and letters typed on a chord line keep the next chords over their letters. The "Chords in [ ]" button goes back to the old way.

### 0.5.7

- **Touch the key to change it**: in the song view the key at the top ("Key of G") is underlined; touch it and a small box opens with −/+ and the 12 keys, and the chords change at once.

### 0.5.6

- **AI Studio chords really come from ChordMini now**: in 0.5.4 and 0.5.5 the chord model could not start after the voice model (only one AI engine may be opened per run), so the old guessing was used without warning. Now all models share one engine, and a second analysis in the same session works too.
- **Drag the parts**: in the AI Studio timeline drag a part's edge or the whole part; the parts next to it shrink or grow with it. A part can be deleted (the one beside it takes its place). Marking a stretch changes only that stretch; other places where it seems to come back are offered, not changed.
- **Zoom**: mouse wheel over the wave, or the magnifying glasses, zoom the timeline; a thin bar shows where you are in the song.
- **Chord check with the recording**: the same timeline (click to play from there), the word being sung lit in yellow like a karaoke, a chord click plays from just before it, the options for a chord open right next to it, and the space bar plays and pauses.
- **Undo and redo**: arrow buttons and Ctrl+Z / Ctrl+Y in the song editor (phone and computer), the AI Studio parts and the chord check.
- **Tidier charts**: a chord line that repeats is written once with the count ("[Am] [F] [Dm] [G] x4"); two choruses side by side are one chorus; chords played between sung lines are no longer lost.

### 0.5.5

- **Version in About**: the About screen shows the version of Palco you have.

### 0.5.4

- **Better chords in the AI Studio**: the chords now come from the [ChordMini](https://github.com/ptnghia-j/ChordMini) chord recognition model (MIT), run on the computer. Repeated choruses get the same chords far more often than before, and you still check where each one goes by dragging it.
- **Edit button on the song**: a wrench icon in the top bar opens the song you are looking at in the editor.
- **More options everywhere**: a short line under the song lists says to hold a song (or right-click it) for more options, and the songs inside sets and folders now have them too: edit, favourite, add to another set or folder.
- **Send to Cifra Club**: Share ▸ "Send to Cifra Club" copies the chart with the chords above the lyrics and opens Cifra Club's page for sending charts, to paste it there (the site has no way for apps to send charts directly).
- **Songs from folders into sets**: when adding songs to a set you can pick them folder by folder, and a song inside a folder can be added to a set from its menu (long press or right click).

### 0.5.3

- **Fix the chords by dragging them**: the AI Studio guesses the chords again, and before the song is created it shows each chord in a box above the lyrics: drag it with the mouse to the right syllable, click a letter to add a chord, or click a chord to delete or change it. The song editor has the same view ("Move chords with the mouse" on the computer, with your finger on phones and tablets).

### 0.5.2

- **AI Studio writes the lyrics only**: it no longer guesses the chords (the guesses were not good enough); it still separates the voice, writes the lyrics, finds the parts and the tempo, and you add the chords in the editor.

### 0.5.1

- **Chords on the exact syllable**: the AI Studio now hears where each sung syllable starts in the separated voice, and puts each chord change on the syllable being sung at that moment, also in the middle of a word ("choco[G]latinho").
- **Better chords in the AI Studio**: the beat is found more reliably (songs with 3+3+2 accents no longer get two thirds of their tempo), and the parts that come back (a chorus) are compared with each other, so every chorus gets the same chords.
- **A chord is written only where it changes**: a chord still sounding from the end of a line is not written again at the start of the next.
- **Fixes**: the Windows installer is built with newer tools; the example songs in the tests are invented.

### 0.5.0

- **Backups to Google Drive, Dropbox…**: Utilities ▸ "Save a backup to Google Drive, Dropbox…" saves everything (songs, sets, sheets and tracks) in one file wherever you choose; Restore ▸ "from a file" brings it back.
- **Choose the language** the first time the app opens.
- **Linux packages for every distribution**: .deb (Ubuntu, Debian, Mint…), .rpm (Fedora, openSUSE…), AppImage (any distribution, no install), Arch package and .tar.gz. Windows installer built automatically on GitHub.
- **Safer library**: if the library file can't be read it is kept aside and the newest backup is brought back, instead of the example songs being saved over it.
- **Fixes**: no password inside the profiles sent to the cloud; cloud sync no longer doubles edited songs or brings deleted ones back; the band link no longer loses slow messages and followers use the leader's key; the internet import's fallback works in every language.
- **Sharps or flats**: in Style ▸ Chords choose to keep the chords as written, or show them all with flats (D# → Eb, D#m → Ebm) or all with sharps (Eb → D#); the key, bass notes and printed PDFs follow.
- **OnSong backups**: a backup made in OnSong (`.backup`) now brings in its songs and also its sets (in their order, with each song's key in the set) and its books (as folders).

### 0.4.0

- **Computer version (Linux; Windows to follow)**: the same app opens in a wide window on the PC, with a menu entry and icon (`packaging/linux/make-package.sh` builds the package).
- **AI Studio (computer)**: give it an MP3/WAV (drop it on the window) or paste a link (YouTube and other sites, through yt-dlp), or search Spotify by song, artist or album and pick a track (through spotDL). It separates the voice from the instruments, writes down the words, finds tempo, key, time and chords, and guesses the parts. Then it asks whether its chorus is right and you mark verses, chorus, bridge, solo… by dragging over the waveform with the mouse. "Create the song" adds the chord chart with the recording attached (and, if wanted, a copy without the voice for playing along).
- **AI Studio on the graphics card**: the voice separation and the lyrics run on the computer's graphics card (NVIDIA, AMD or Intel) when there is one — a 3-minute song now takes about 20 seconds instead of nearly four minutes. Without a card it still works on the processor.
- **AI Studio, better chords and faster**: chords land on the syllable where they change and every line starts with its chord; the analysis skips the instrumental stretches (about a third faster, and fewer invented words).
- **AI Studio, lyrics from the video**: with a YouTube link, lyrics written in the video's description are found and used (you can check or clear them).
- **AI Studio, right lyrics**: paste the lyrics you have and the app lays each word where it was sung, keeps your lines, finds chorus, pre-chorus and bridge from the stanzas, and puts the chords above.
- **Computer and tablet** (Utilities): the same songs, sets and attachments on both over the WiFi, no cloud — pair once with a 4-digit code. A change on one side reaches the other (audio recordings stay on the computer), a deleted song goes to the recycle bin on both, and if both changed the same song both versions are kept. One device can also control the other (same song, page and position).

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

## Desktop (used for checks)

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

Songs are stored in the user data folder (`Palco/library.json`); exports ask where to save, starting in `Documents/Palco`.

## Android

The same crate builds as an Android library (`android_main` in `src/lib.rs`, eframe with
`android-native-activity`). A ready APK (Android 8+; 64-bit ARM, 32-bit ARM and x86_64 inside) is attached to each GitHub release,
signed with a test key: copy it to the phone and allow "install unknown apps".

Rebuild (tools installed on this machine in the user folder: SDK/NDK in `~/Android/Sdk`,
Java for signing in `~/.local/palco-tools/jre`):

    export ANDROID_HOME=~/Android/Sdk ANDROID_NDK_ROOT=~/Android/Sdk/ndk/27.3
    export PATH=~/.local/palco-tools/jre/bin:$PATH
    export CARGO_APK_RELEASE_KEYSTORE=~/.android/debug.keystore CARGO_APK_RELEASE_KEYSTORE_PASSWORD=android
    cargo apk build --lib --release        # -> target/release/apk/palco.apk

Android draws with wgpu (Vulkan / OpenGL ES). Tested on an Android 13 tablet emulator (1280×800):
opens, draws, keeps clear of the taskbar, taps work. A crash on start is logged to `adb logcat -s Palco`
and to `last-error.txt` in the app's private folder.

Typing: the system keyboard is routed through a tiny Java helper (`android/Ime.java`) so
letters like ç, ã and é work. `android/Web.java` opens pages that refuse apps (Cifra Club) in a
hidden browser with ads blocked. `android/Files.java` opens the system file picker, "save as",
share sheet and print dialog; `android/Midi.java` talks to USB and Bluetooth MIDI devices. Their compiled form `android/palco-ime.dex` is checked in; after
changing a Java file run `android/build-dex.sh` (needs Java and the Eclipse compiler jar in
`~/.local/palco-tools/ecj`).

The tuner needs the microphone permission (declared in the manifest; allow it in the
phone's app settings if it is not asked for).

## Computer: AI Studio and sync

The AI Studio runs only on the computer. On first use it downloads three models into
`~/.local/share/Palco/modelos` (about 650 MB): MDX-Net "Voc_FT" (voice separation, run with ONNX Runtime),
Whisper large-v3-turbo (words, run with whisper.cpp) and ChordMini's BTC chord model
([ChordMini](https://github.com/ptnghia-j/ChordMini), MIT, turned into ONNX and kept on this project's
releases; its input, a constant-Q spectrum like librosa's, is worked out in Rust). Everything then works offline.
Links are fetched with [yt-dlp](https://github.com/yt-dlp/yt-dlp) and, for YouTube, [Deno](https://deno.com) (both downloaded on first use). Spotify tracks are fetched with [spotDL](https://github.com/spotDL/spotify-downloader), which takes the audio of the matching track from YouTube Music, and [FFmpeg](https://ffmpeg.org) (about 170 MB on first use). Only use
recordings you have the right to use.

    ./target/release/palco --analyse song.mp3 [models folder] [language]   # chart without the window

Sync between devices: the computer listens on TCP port 48732 and announces itself on UDP 48730
(the same beacon port as the band link). The tablet sends its library; the computer merges it with
what both had at the last sync (three-way) and both keep the result.

Graphics card: the normal build (`gpu` is on by default) runs Whisper on the graphics card through Vulkan and the voice
separation through ONNX Runtime's WebGPU provider (Dawn, BSD-3-Clause; `libwebgpu_dawn.so` /
`webgpu_dawn.dll` must sit next to the program). Both fall back to the processor; `PALCO_GPU=off`
forces it, `PALCO_TIMES=1` prints how long each stage takes. Building it needs the Vulkan SDK (`VULKAN_SDK`) and
libclang (`LIBCLANG_PATH`) for the whisper.cpp bindings; `cargo build --no-default-features`
builds without it. Recent SDKs' `glslc` refuse one of whisper.cpp's shaders when optimising; compile
that shader without `-O`, drop the repeated `OpExecutionMode … RoundingModeRTE` and run `spirv-opt -O`.

Linux package: `packaging/linux/make-package.sh` → `dist/palco-<version>-linux-x86_64.tar.gz`
(program, graphics-card library, icon, menu entry, `install.sh` for the user's own folder). The script builds
whisper.cpp for any PC with AVX2 (`GGML_NATIVE=OFF`) in its own target folder.
`packaging/linux/make-packages.sh` makes all the Linux packages (.deb, .rpm, .AppImage, Arch, .tar.gz).
Windows: `.github/workflows/build.yml` builds `palco.exe` on GitHub's Windows machines and the installer
with Inno Setup (`packaging/windows/palco.iss`); it also runs the tests on every push.

## Linux sound

The desktop build needs the ALSA development package (`sudo apt install libasound2-dev pkg-config`
on Debian/Ubuntu).

Live check of the internet import (needs network): `cargo test --lib live_ -- --ignored --nocapture`.

## Credits

- AI Studio, downloaded when first used (not part of this repository): [whisper.cpp](https://github.com/ggerganov/whisper.cpp) (MIT) with OpenAI Whisper weights (MIT); [ONNX Runtime](https://github.com/microsoft/onnxruntime) (MIT) with [Dawn](https://dawn.googlesource.com/dawn) for the graphics card (BSD-3-Clause, shipped with the computer version); the MDX-Net vocal model from [Ultimate Vocal Remover](https://github.com/Anjok07/ultimatevocalremovergui) (MIT); [yt-dlp](https://github.com/yt-dlp/yt-dlp) (Unlicense); [Deno](https://github.com/denoland/deno) (MIT); [spotDL](https://github.com/spotDL/spotify-downloader) (MIT); [FFmpeg](https://ffmpeg.org) (GPL/LGPL, run as a separate program).
- Backups from other apps are read with [SQLite](https://sqlite.org) (public domain) through [rusqlite](https://github.com/rusqlite/rusqlite) (MIT).
- [Inter](https://github.com/rsms/inter) typeface by The Inter Project Authors, under the SIL Open Font License 1.1 (`assets/fonts/Inter-LICENSE.txt`).
