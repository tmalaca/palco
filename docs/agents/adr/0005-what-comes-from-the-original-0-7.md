# 0005: What comes from the original Palco 0.6.0 to 0.7.3

**Context.** The original rewrote its published history, so its new commits share no ancestor with the ones merged here before, and its tags have the same names with other contents. Between 0.6.0 and 0.7.3 it also added downloads of programs (spotDL, FFmpeg, Deno, yt-dlp), a second reading of its own sync engine, and animations of its own.

**Decision.**
- *Merging*: two commits hold the original's trees, one with what was already here (0.5.9, recorded with `-s ours`) and one with 0.7.3. Git then has a real common base, and the next round adds one more commit on top of the last.
- *No downloaded programs*: Spotify in the Studio is left out. It fetches the latest spotDL, FFmpeg and Deno at run time and uses Spotify's anonymous web token. ADR 0004's rule stands: Palco runs what the person installed.
- *Sync*: `crate::lan` stays the only engine. From the original came the sending of the announcement through every network (`app/nets.rs`), so the USB cable works, and the rule that recordings do not travel to tablets.
- *Recordings*: a tablet says in `Hello` whether it keeps audio. One from before this does not say, and gets none. Files already on it stay, and are still sent to a computer that lacks them.
- *Movement*: `anim.rs` (menus, pages, scrolling) obeys `motion::reduced()`. Where this edition already had an entrance, only the way out was taken.
- *One window*: a second Palco hands its files to the first through a folder beside the library, and closes. Two would write over each other's library.
- *Windows page reader*: sites that answer only browsers are read in WebView2, in a second process of the same program. Elsewhere the person copies the chart by hand.
- *Left out as before*: Linux packages, the Windows installer, the original's release workflow and its translated READMEs, which describe its own downloads.

- *Nothing leaves unasked*: the original searches lyrics sites by itself when a video has none, and points "Sync now" at any computer found on the cable. Here lyrics are searched on the button, "Sync now" keeps to the remembered computer, and the one on the cable has its own row. Sites without HTTPS are not asked.

**Trade-offs.** A tablet used to play backing tracks no longer gets new ones by sync; they have to be attached there. The code sent over the cable or the Wi-Fi is as readable as before.
