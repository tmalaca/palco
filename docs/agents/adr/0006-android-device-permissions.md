# 0006 — Device permissions after Android restore

## Context
ADR 0004 excludes device codes and sync bases from backups. Android saved them with the songs. A failed write to the separate file from ADR 0002 can also leave an old grant on disk.

## Options
1. Exclude the whole library from Android backup. A phone replacement would lose the automatic copy of the songs.
2. Keep device grants in no_backup alone. An interrupted revocation could leave the old grants active.
3. Keep the grants in no_backup and match a generation in both files.

## Decision
Use option 3. Only a matching, nonempty generation restores LAN pairing, its bases and automatic MIDI permissions. A failed private write leaves the saved library without a generation. Reuse the generation for unchanged settings. The cloud password retains the server checks in ADR 0002.

## Trade-offs
An interrupted update between writes can require pairing again. Existing Android users must re-enable sharing and MIDI. The identifier coordinates the two writes and provides no authentication. Previously uploaded backups may retain earlier codes until replaced.
