# 0006 — Device permissions after Android restore

## Context
ADR 0004 excludes device codes and sync bases from backups. Android saved them with the songs. A failed write to the separate file from ADR 0002 can also leave an old grant on disk.

## Options
1. Exclude the whole library from Android backup. A phone replacement would lose the automatic copy of the songs.
2. Keep device grants in no_backup alone. An interrupted revocation could leave the old grants active.
3. Keep the grants in no_backup and match a generation in both files.

## Decision
Use option 3. Only a matching, nonempty generation restores LAN pairing, its bases and automatic MIDI permissions. A failed private write leaves the saved library without a generation. If the disk refuses both files, remove a private file that allows more than the person does now. Reuse the generation for unchanged settings. The cloud password retains the server checks in ADR 0002.

Up to beta.1 the private file had no generation. Keep the LAN bases saved with the songs in that case, and none of the permissions: without the bases, the first sync would take a song edited only on the tablet for one edited on both sides.

On computers the permissions stay in the library file. Recovering a previous library there also turns sharing and MIDI off and drops the code, because that copy may predate a revocation.

## Trade-offs
An interrupted update between writes can require pairing again. Removing the private file on a full disk can require typing the cloud password again if the app is closed before the next save. Existing Android users must re-enable sharing and MIDI. The identifier coordinates the two writes and provides no authentication. Previously uploaded backups may retain earlier codes until replaced.
