# Known traps

Add a line whenever something non-obvious costs time.

| Trap | What to do instead |
| --- | --- |
| `BufRead::read_line` with a read timeout: what came before the timeout is lost if the buffer is cleared | Keep the bytes between reads (`Lines` in `app/follower.rs`) |
| A socket accepted from a non-blocking listener is itself non-blocking on macOS, but not on Linux | Set it explicitly after `accept` |
| A new field in `Song` changes every fingerprint, so after an update every song looks edited | Give it `skip_serializing_if` for its default value (see `sync::song_version`) |
| Changing something while bringing it in from the cloud (a name, an id) counts as an edit: devices then keep answering each other | Keep what arrives as it is; test three devices until nothing changes (`sync.rs` tests) |
| `--screenshot` opens a real window | `PALCO_SHOTS=<dir> cargo test --test smoke` draws off-screen |
| All six smoke tests fail with `NoSuitableAdapterFound` before drawing | Off-screen WGPU still needs a graphics adapter. Rerun headless with Metal access on macOS and use a fresh `PALCO_SHOTS` directory so old captures cannot pass for new ones |
| Starting `PalcoApp` in a test without `export_dir` writes to the person's Documents | Always give `Launch` both folders |
| `eframe::App::on_exit` takes an argument on desktop (glow) and none on Android (wgpu); desktop checks do not notice | Type-check the Android target after touching `impl eframe::App` |
| Drawings are stored in page coordinates: a taller header or section name moves the words away from them | Keep the row heights of `layout_song` (it advances by the old sizes, whatever size it draws) |
| The app is running on Android (`pidof` answers) but the screen is black: `egui-wgpu` drops the frame when the surface changes and asks for no other | Keep the periodic repaint in `update`; judge a start by its picture, as the emulator step in CI does |
| Translucent colours look different on Android and desktop (and in the screenshots of the tests) | Mix with `lerp_color` and paint opaque |
| `FontFamily::Name` panics when it is not registered, as in a test with a bare `egui::Context` | Call `theme::set_fonts` first; use `theme::bold` and `theme::title`, never the name |
| Cutting text by bytes (`&s[..400]`) panics inside an accented letter, and a panic in a worker thread leaves the screen waiting | Cut at `is_char_boundary`; treat a disconnected channel as an error (`Job::poll`) |
| Packaging with `cargo-apk` (its settings are still in `Cargo.toml`) leaves out the band invitation | Use `scripts/apk.sh` and `android/AndroidManifest.xml`. The backup rule stays as in ADR 0002 |
| The layout golden changes language when PALCO_LANG is set | Keep the measured English labels in the coordinate test. Render translated screens separately |
| Headless Chrome still needs a macOS Mach service and the emulator needs a hypervisor | Keep site screenshots and the disposable emulator on hosted Linux when the Mac sandbox refuses access |
| Treating a song's old identity as deleted, when two devices turn out to have the same song, empties the sets that name it | Record what it became in `Library::renamed` (`src/names.rs`). After touching sync, run `PALCO_SEEDS=2500 cargo test --lib names::` |
| A second ONNX Runtime environment is refused ("only one environment is allowed per process") and the Studio falls back to the old chords without saying so | Every model takes `runtime()` in `src/studio_engine.rs`. After touching the Studio, run `palco --analyse` on a recording and look for "chord model:" |
| The original's history was rewritten: `git merge` finds no common base, and `git fetch --tags` refuses its tags | Commit its new tree on top of the last "Original Palco …" commit and merge that (ADR 0005). Fetch without tags |
| A merge keeps an enum's new variant and drops the only line that builds it: tests pass, and only "never constructed" tells | Compile with the warnings on before resolving anything else, and read each one |
| `egui_kittest` steps a quarter of a second a frame: a 0.24 s movement is over after two | Look at one frame (`run_steps(1)`), or call the function with the time |
| Code only for Windows (`webwindow.rs`, parts of `ime.rs`) is not compiled on a Mac: a name lost in a merge shows only in CI | Push the branch early and read the `windows` job before the rest |
| A port taken with `bind(0)` and let go for a test is sometimes given to an outgoing connection of another test before it is used again | Take one below the system's own range (`free_port` in `app/tests_devices.rs`) |
| `set_read_timeout` answers "Invalid argument" on macOS once the other side has closed | Set it right after connecting |
| Something that arrives late (a download, a file opened from outside) takes the screen from an editor with unsaved text | Save the draft first (`keep_draft` in `files.rs`), and navigate only if the panel that asked is still open |
| On Android (AAudio) the callback and playback times come from two clocks: their difference can be hours | Believe it only under one second, else use the buffer's length (`until_heard`) |
| Tests that write a fixed name in the temporary folder pass alone and fail beside another test or another worktree | A name of its own for each (`sync::new_uid`), or one at a time (`SHEETS` in `tests/smoke.rs`) |
| A drawing test that looks for "some red" also finds the orange of the buttons, and passes on a page that never came | Look at the picture once, and count a colour only the page has |
| Two fixes that merge without a conflict can still disagree: one removed a file it could not attach, the other counted on it being there | After a merge, read every caller of a function that both sides changed |
| Android opens MIDI instruments one by one after `start` returns: what is sent at once goes nowhere | Leave it in `midi_wait` (`app/midi.rs`) |
| A look ahead in `song::parse` for each line of one kind makes a few KB of text freeze the app, at every start and on every synced device | Add the mark to `a_text_full_of_one_mark_is_read_at_once` (`tab.rs`) |
| A database in a file from somebody else can hold views and queries that never end | Only real tables, with a time limit (`onsong_database`) |
| The emulator of CI sometimes leaves the app's first picture empty ("Status: timeout", its own launcher does not answer either) | Run the `android` job again; twice in a row is a fault of the app |
| Two lists matched with `find` inside a loop (songs and set items of an imported file) take minutes with a small file made on purpose | A `HashMap`, and each group taken out once (`onsong_within`) |
| A sandbox can reject every loopback bind with PermissionDenied. Searching for another port forever stalls the suite | Retry only AddrInUse and report the original error for anything else. Run network tests in CI |
| Text handed to the library in memory is not saved yet: removing the draft at that moment loses it if the disk refuses the library | The draft goes only after `save_now` succeeds (`hand_draft` and `draft_saved` in `app/draft.rs`) |
| `str::lines` and `split('\n')` do not end a line at a lone `\r`, but `song::parse` does: a filter by lines lets the hidden one through | Turn `\r\n` and `\r` into `\n` before filtering text from another device |
| `openOutputStream(uri)` on Android 10 and later does not cut what was in the file: a shorter copy keeps the end of the old one, and a ZIP no longer opens | Open with `"wt"` to write over a file (`Files.rewrite`) |
| `android/build-dex.sh` stops when the machine has no ECJ or another SDK | It falls back to `javac`; name what is installed: `PLATFORM=android-36 BUILD_TOOLS=35.0.0 sh android/build-dex.sh` |
| A page may start in the middle of a section: a test that looks for a section's name after turning the device fails with nothing wrong | Follow the first line of the page (`turning_the_device_keeps_the_place`) |
