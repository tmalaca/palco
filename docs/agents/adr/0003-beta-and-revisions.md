# 0003 — Independent beta and local revisions

## Context
Palco beta must coexist with the original app. Older peers compute fingerprints from song data. Editing a song needs a way back without shipping previous lyrics to every device.

## Options
1. Add revisions to each song. Every edit changes the synced payload and all devices must understand the journal.
2. Keep a bounded, local journal on the library keyed by song UID. One atomic save covers the text and its history.
3. Use a separate database. It scales further but introduces another transactional boundary.

## Decision
Use option 2. Store at most ten prior texts per song, 8 MiB total, skipping individual texts above 2 MiB. The editor loads a revision as a draft. Saving makes the previous text a revision. Exclude the journal from WebDAV and exported copies. Preserve it in the Android library when separating login data. Deleting a song locally removes its journal. The beta uses com.tmalaca.palco and separate desktop data and export directories. Users can import existing material explicitly.

## Trade-offs
History applies to editor saves, not batch edits or changes made elsewhere. The journal increases local save size. Android's automatic backup copies the library to the person's Google account, revisions included, and up to 8 MiB of them count towards its 25 MB limit; a separate file in `no_backup` would avoid this at the cost of a second save to keep in step. Old device backups can still contain it. Test builds signed with different keys require exporting first and reinstalling on Android.

A QR invitation contains only a private IPv4 address. A cold Android launch fills in the Band form and still requires Follow. This does not authenticate a band or encrypt its traffic. Only use Band on a trusted network.
