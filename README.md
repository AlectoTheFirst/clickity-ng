# keythock

Keyboard sounds from Mechvibes sound pack `.zip` files. No browser engine, no UI framework.

## Windows
1. Put `keythock.exe` anywhere and run it.
2. Pick your pack's `.zip` (do not unzip it). It is remembered.
3. The tray icon (near the clock) has: open another pack, mute, volume, start with Windows, quit.

You can also drag a `.zip` onto `keythock.exe`. Settings are in `%APPDATA%\keythock\settings.txt`.
Keep the zip where it is; it is read again on each start. If you move the exe, tick "Start with Windows" again.

- SmartScreen may warn because the exe is unsigned ("More info" then "Run anyway").
- Windows does not pass keys typed into "Run as administrator" windows to normal apps, so those are silent.

## Linux
    keythock pack.zip [--volume 70]      # play while you type
    keythock pack.zip --check            # only check that the pack loads
Reading the keyboard needs the `input` group: `sudo usermod -aG input $USER`, then log in again.
Note that this lets any program of yours read all keystrokes.

## Build
    cargo build --release                # Linux needs libasound2-dev; Windows needs only Rust
    PACKS=/folder/of/zips cargo test --release -- --nocapture

## Why it is light
- Waits on the operating system for keys; nothing polls.
- The audio stream pauses about 1.5 s after the last sound and closes after 30 s.
- Only the audio that keys actually play is kept in memory (16-bit, mono when possible).
- Only listens to the keyboard (Raw Input / evdev). Nothing is logged, saved or sent.

## Pack formats
Mechvibes 2 (`single` and `multi`, including `-up` release sounds and `{0-4}` random files)
and Mechvibes 3. Keyboard packs only. Keys a pack does not define use the "A" sound.
