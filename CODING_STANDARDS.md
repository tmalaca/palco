# Coding standards

What `scripts/check.sh` cannot decide. Read it before reviewing a change.

1. **Pure core, thin adapters.** Rules live in files without screen or network (`sync.rs`, `library.rs`, `song.rs`…). `app/` draws and calls them; `cloud.rs` only talks to the server.
2. **Never lose the person's songs.** Anything that replaces or removes library data first keeps a copy, and stops if the copy fails. The library is written only through `storage.rs`.
3. **Failures are shown.** No `let _ =` on a save, a download or a copy the person counts on.
4. **Text is for people.** Decide on types and status codes, never on a message: it is translated. New text goes in `src/i18n/strings.tsv` in all four languages.
5. **Secrets stay on the device.** Whatever leaves the app's folder goes through `Library::without_secrets`.
6. **Tests are headless** and never touch the person's folders, microphone, MIDI or the internet. Screens are drawn off-screen in `tests/smoke.rs`.
7. **`app.rs` holds shared state only.** A new area of the screen gets its own file in `app/`.
