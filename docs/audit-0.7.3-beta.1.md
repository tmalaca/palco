# Audit of 0.7.3-beta.1

What each part of Palco does, checked by using it: driven headless through the real screens, against local servers (WebDAV, LAN, band) and, for the Studio, with the real models on recordings whose chords and words are known. "Fixed" means it was broken, a test failed because of it, and that test now passes. The suite had 314 library tests, all passing, before the audit: they did not cover these defects.

## Verdict by area

| Area | Works as it was | Was broken, fixed |
| --- | --- | --- |
| Reading and stage | Home, Prepare, Stage, Rehearse, menus, the settings | Rotating the device lost the place; pedal and wheel ignored in autoscroll and sheet music; `A` in Pages; taps on the left quarter; slow pinch; capo, tempo and duration written twice in ChordPro; the first line after `{title}` lost; `Cma7` read as minor; ♯ not drawn; Do-Re-Mi by language; text over text; words split in Stage; clock on phones; sheet settings hidden |
| Library and editor | Sets, tags, bin, history | Text lost when the editor closed or the app was killed; a failed save said nothing; permanent deletes on one tap; the copy made before a restore could not be opened; `--open` changed the library; accents in sort, search and tags; dates in UTC; renaming a folder mixed sets; the bar named one next song and opened another; "Write to the song" changed the key in other sets; searching 2,000 songs took over 110 ms a frame, now about 3 |
| Import, export, print | PDF, ChordPro, OnSong, SongbookPro and OpenSong files made for the tests | Sharing used the original key; the import folder doubled the library or left out new sets; packages hidden by a set of the same name; scans in a ZIP dropped; no common limit when unpacking; scans not printed; printing froze the screen; long lines and titles; text encodings |
| Songs from the internet | Ultimate Guitar, Vagalume, Letras.com.br, Tekstowo, KBoing, LyricsMania, Paroles.net, eLyrics, Lyrics On Demand, OldieLyrics, Musica.com, NetEase, lyrics.ovh, LRCLIB | Messages when a site refuses the page |
| Sound, metronome, tuner | Playing and looping | Wrong track at the start of a song; seeking; silent failures; recordings lost on close; metronome drift (7.7 ms in ten minutes at 97 BPM, now under one sample); drums in 5/4, 6/8, 7/8, 9/8 and 12/8; tuner at 88.2 kHz; volumes not kept |
| Cloud, nearby devices, band, projector, MIDI | Sync rules between three devices, 2500 random runs | First sync to an empty folder always failed; redirects; the 60 s cut-off; technical error messages; a slow visitor could hold the nearby sync; interrupted sends; band messages between clocks that differ; a very large page number crashed the app; a mistyped address could bring an old version back; MIDI lines were not sent until the MIDI screen had been opened, and any song could then send them (now switched on once, on each device) |
| AI Studio | Backing without the voice, unreadable files | "Create the song" out of reach in a 900x600 window; words late, so chords fell on the wrong syllable; silence gave a song in F; instrumentals got lyrics; cancel, back or another recording lost work; half-downloaded models accepted; `--analyse` ended with success after an error |
| Every screen on a phone 360 wide | | 28 cases of controls cut off, none now, in the four languages |

## AI Studio, measured

Synthetic voice (`say`), one word a beat; not real singing.

| | English, 100 BPM, 4/4 | Portuguese, 84 BPM, 3/4 |
| --- | --- | --- |
| Tempo, metre, key | right | right |
| Right chord, by beat | 222/224 | 116/120 |
| Wrong words | 2 of 112 | 1 of 68 |
| Chord changes on the right syllable | 35/35 | 22/25 |

## Known limits, not changed

- The Studio can still hear some tempos at half or double speed. A strong half beat below 90 BPM is now taken as the faster beat (a synthetic 168 BPM is no longer 84), but tuning the rest needs real songs.

## Fixed after this audit

- ALAC in M4A plays; `lossless.m4a` now decodes instead of being refused.
- Opus in Ogg plays through `opus-pure` (pure Rust, no native library), with seeking and the player's worker thread.
- A cut MP3 with a Xing, Info or VBRI tag says it is cut short; without one the length is only a guess and nothing is claimed.
- A learned pedal key can be cleared on the MIDI screen.
- Text in "Só a letra" is kept beside the library (`rascunho-letra.json`): closing the panel or the app does not lose it, and adding the song removes it.
- The projector bar has its own strip above the song, so it no longer covers the title; turning the projector off leaves the desktop projection window open.
- In the Studio review, the tempo (half, double, −1/+1 BPM), key (±1 semitone, relative major/minor) and time signature (3/4 or 4/4) can be corrected before creating the chart, so a half/double beat still produces the right chart.
- On stage, the show clock shows elapsed time, time left and the expected end; "Before the show" shows the set's total time and how many songs still have no duration.
- The backing track can repeat an A–B stretch: mark A and B on the track bar, see the region on the progress bar, and playback wraps from B back to A.
- A set can have a planned start time ("HH:MM"); the stage clock then says whether the show is ahead, on time or behind the plan.
- MIDI pedals can also play/pause the backing track, toggle the metronome, cycle the A–B loop, and go to the next/previous song of the set.
- On stage, the position button opens a quick jump to any song of the set, with search, without leaving the show.
- Count-in: with the option on, the backing track or autoscroll starts after one bar of metronome clicks (and a running metronome stays on).

## Not proven: needs the real device

Bluetooth pedals, pinching, Android (battery, permissions, killed app, file picker, share, print), sound heard against the flash, unplugging headphones, the refused microphone on macOS, MIDI equipment, two devices finding each other, the USB cable, scanning the QR code, the projection window, a real Nextcloud, real SongbookPro and OnSong backups, the Windows page reader, the Studio with real singing, on a graphics card and from links.

## Changes a person notices

- Deleting for good asks first.
- A song's MIDI messages go out only after "Send the songs' MIDI messages" is switched on in Utilities ▸ MIDI; SysEx has a second switch.
- The import folder brings only what is new. A song corrected here since it came in stays as it is; a set whose songs were reordered here comes in again beside it, as "Name (2)".
- A Palco backup in the import folder is not read as songs: use Restore.
- Files of a package that are too large to read are counted and said.
- After changing the cloud folder, the first sync is by hand; opening the app does not start it.
- "Black screen" sends nothing of the hidden slide to the projector page.
- The Studio takes recordings up to 30 minutes; a picture of a document takes up to 60 pages.
- After the last song of a set, › stays there.
