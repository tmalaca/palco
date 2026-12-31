# 0008: What comes from the original Palco 0.8.0 to 0.9.0

**Context.** The original changed its look (colours, a sidebar, typeface, icon) and added a manual, a drawn pedal page, an automatic copy to the cloud and a tempo box. This edition has its own look, a home screen, a stage and a rehearsal, and MIDI actions the original lacks. The merge follows ADR 0005: a commit with the original's 0.9.0 tree, recorded with `-s ours`, and the features written on top.

**Decision.**
- *The look stays ours*: no colours, sidebar, typeface, icon or clock of the original.
- *One list of actions*: `pedal::Action` serves both the keys of a pedal and MIDI. The MIDI number belongs to the action, the key to the button. An action from a newer version is read as "nothing".
- *A key worked out from the chords is a guess*: it lives in `Meta.guess`, never in `Meta.key`. Screens use `tone()`; exports, the check before a concert and the text of the song keep to what was written.
- *The header may not grow*: "Likely key" and "Set BPM" are drawn only in room that is already there, because drawings are in page coordinates.
- *The automatic copy belongs to one device*: `Settings.copy` is left out by `without_secrets` and by profiles, as the permissions are (on Android it is kept beside them, ADR 0006). Each device writes a file of its own name. On a computer the copy before is kept. Nothing is copied when the library could not be opened or is empty, and a failure is shown.
- *Cloud folders are looked for only when asked*, since macOS may ask the person for permission.
- *Android's browser engine*: a crash no longer closes the app, and an engine that does not answer is said so. The original's restart, which opens the volume panel and ends the process, is left out.
- *The manual is written for this edition*, in four languages, and tests check that they tell the same things and that every button they name exists. It opens from Utilities and Home; the first start asks for nothing more than the language.

**Trade-offs.** On Android the chosen file is written over in place, so a failure half way leaves it damaged until the next try (within half an hour with the app open); the app says the copy failed. Pages may now cut a section where a large blank would be left, so an old habit of "one section, one page" can change.
