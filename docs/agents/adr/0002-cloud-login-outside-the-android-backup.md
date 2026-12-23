# 0002 — Cloud login outside the Android backup

## Context
Android copies an app's `files` folder to the person's Google account by default. The library is there, and the cloud password was inside it. The packager (`cargo-apk`) cannot write `android:allowBackup` in the manifest.

## Options
1. **Change the packager or patch the manifest.** One attribute, but a new build chain to maintain, and it also switches off the backup of the songs, which people do want.
2. **Keep the login in its own file in `no_backup`,** which Android always leaves out.
3. **Android Keystore.** Encrypts it as well, but needs Java code and a recovery path when the key is lost.

## Decision
Option 2 (`storage::save_apart`). The first save by this version moves the login and cleans the previous copy of the library. On computers nothing changes: one file only its owner can read. If the login file cannot be written, only the unchanged login already in the library stays there until it can be moved. A replacement stays in memory until a save succeeds. The app warns the person and still saves the songs.

The password belongs to the server it was typed for (`login.rs`): with another scheme, host or port it is forgotten before anything is sent. Syncing when the app opens only happens with a server that has already answered on this device.

## Trade-offs
- After moving to a new phone the songs come back and the password has to be typed again.
- Damaged libraries put aside earlier (`library-danificada-*.json`) are not cleaned: they cannot be read.
- Copies Google already holds keep the old password until the next backup replaces them.
- After this update, whoever syncs when the app opens has to press "Sync" once by hand.
- A login typed inside the address moves to the user and password fields. When it is not certain where it ends (a "/" or "@" in the password, or typing not finished), the address is refused and never written outside this device.
- In an address like `https://name:12/word@server`, "12" is taken for a port and the login is not recognised. Such a password goes in its own field.
- Encrypting the login later only touches `save_apart` and `read_login`.
