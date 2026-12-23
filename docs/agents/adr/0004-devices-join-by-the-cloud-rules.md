# 0004: Two devices on the Wi-Fi join by the cloud's rules

**Context.** The original Palco 0.4.0 brought computer–tablet sync with its own way of joining libraries (`Base` fingerprints, sets by name) and used it for the cloud too. This edition already joins by identity and tombstones (ADR 0001). Its protocol read up to 512 MB before checking a 4-digit code, answered other devices from the first start, and sent the library alone at start-up to the last address used.

**Options.**
1. Take the original's engine for both. Loses tombstones, conflict copies and what devices already remember of the cloud.
2. Keep both engines. Two sets of rules for one library: a song deleted by one comes back by the other.
3. Join by `crate::sync` everywhere, and remember per device only what was last seen there.

**Decision.** Option 3. `crate::lan` lends each device's `Base` to `sync::merge` as `synced`, then puts the cloud's back. Only the tablet keeps a base, sent with each request and moved on once the answer is on its disk, so a sync cut in the middle undoes nothing. A deletion also covers the version in the base. The computer decides conflicts and the tablet takes its answer; the version that lost goes to the recycle bin on both. The code has 6 digits and is asked before anything big is read; five wrong ones turn answering off. Answering is off until the person asks for it, and nothing syncs by itself at start-up. The code and the bases are in no backup and no cloud copy (`without_secrets`). A song brought in on two devices goes by the smaller of its two identities everywhere, and `Library::renamed` (`src/names.rs`), sent with the library, says what the other became. Treating the old name as deleted was tried and emptied sets. The same conflict met again after a lost answer adds no other copy.

**Trade-offs.** It does not talk to the original app. Nothing is encrypted, so the code and the songs can be read by whoever listens on that network; the screen says so. The tablet does not check which computer answers: one that takes its name on the same network gets the code and the songs, and whoever has the code can change and delete songs. Encryption would need a key exchange, for instance by QR like the band's invitation.

Also from that merge: the AI Studio is the cargo feature `studio`, left out of the plain build and of Android because it needs cmake and libclang; Palco runs an installed yt-dlp but downloads no programs. The Linux packages, the Windows installer and drawing on the graphics card were left out for now.
