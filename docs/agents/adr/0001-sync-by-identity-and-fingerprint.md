# 0001 — Sync by identity and fingerprint

## Context
Copies were joined by comparing song texts and set names. An edited song came back as a second song, a deleted one returned, and changes to a set never reached the other devices.

## Options
1. **Last change wins, by clock.** Small, but device clocks are often wrong and the losing edit disappears silently.
2. **Identity, last synced fingerprint and tombstones.** Needs three new pieces of data; tells apart "only here", "only there" and "both" without clocks.
3. **Event log or CRDT.** Joins edits inside a song, but needs a new file format and much more code for a library edited by one person or a small band.

## Decision
Option 2 (`src/sync.rs`). When both sides changed, this device's version stays and the other is kept: a song in the Trash, a set as "name (2)". A version made from ours (the cloud copy says which one it was based on) replaces ours without a conflict. An edit wins over a deletion. Before a sync changes or removes anything here, the library is copied to `palco-antes-da-nuvem.json`. Writing to the cloud is conditional (ETag) and refused if there is something there this device has not seen.

Older libraries get identities derived from their content, so equal songs on two devices match.

Songs without a common identity are the same only if their text and their attached files are the same: two scans called "scan" stay two songs. What was last seen belongs to one cloud folder (`synced_with`); with another one, differences count as changes on both sides, once it has answered.

## Trade-offs
- Going from one cloud folder to another and back: songs changed elsewhere meanwhile come as conflicts (this device's version stays, the other goes to the Trash).
- All devices must run this version. An older one writes the library back without identities or tombstones.
- Two sets may have the same name: renaming one on arrival would count as an edit and never settle.
- Songs already different on two devices before this version stay as two songs once.
- Servers without ETag have a short window in which two simultaneous syncs can overwrite each other.
- Files attached before this version keep names like `6-scan.pdf`; if two devices used the same one for different files, one of them shows the wrong sheet until it is attached again. New names are never reused.
- Tombstones are never cleaned up (some 80 bytes each).
- The whole library is one file: past a few thousand songs with drawings, syncing slows down and should move to one file per song.
