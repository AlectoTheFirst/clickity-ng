# Clickity (fork)

Clickity plays the sounds of a Mechvibes keyboard sound pack while you type. It runs on macOS 26 or later and on Linux.

The original code of Clickity is at [frypan05/clickity](https://github.com/frypan05/clickity). This repository is an independent fork of that code.

## Sound packs
1. Download a keyboard sound pack for Mechvibes 2 or 3 from [Mechvibes](https://mechvibes.com/).
2. Keep the pack as a `.zip` file at its download path.

Clickity reads Mechvibes 2 packs of the types `single` and `multi`, with `-up` release sounds and `{0-4}` random files. It also reads Mechvibes 3 packs. It reads keyboard packs only. A key press that the pack does not define plays the sound of the "A" key.

## macOS
### Build and install
`installer/macos/release-local.sh` runs the tests and builds the universal app. It signs the app with a Developer ID Application certificate and the Hardened Runtime. It makes and signs the `.dmg`, notarizes it, staples the ticket, and does a check of the disk image with `stapler` and `spctl`. The app has no entitlements.

The script needs Xcode, the Rust targets `aarch64-apple-darwin` and `x86_64-apple-darwin`, and these environment variables:

| Variable | Value |
| --- | --- |
| `CLICKITY_BUNDLE_ID` | The bundle identifier. Use the same value for every build. |
| `CLICKITY_NOTARY_PROFILE` | A keychain profile from `xcrun notarytool store-credentials` |
| `CLICKITY_SIGN_IDENTITY` | Optional. The SHA-1 hash or the name of the signing identity. The default is the only Developer ID Application identity in the keychain. |

The disk image is `target/release-local/Clickity-<version>.dmg`.

1. Open the `.dmg` and drag Clickity onto Applications.
2. Open Clickity. If no pack is saved, Clickity asks for a pack `.zip`.
3. In the Clickity menu in the menu bar, choose "Allow Input Monitoring…".
4. In System Settings > Privacy & Security > Input Monitoring, turn on Clickity.
5. Choose "Quit & Reopen".

### Use
Clickity has an icon in the menu bar. The icon is a keyboard when Clickity has the Input Monitoring permission and a loaded pack. In other states, the icon is a warning sign.

The menu has these items:

| Item | Function |
| --- | --- |
| Pack name, or "No pack" | Shows the loaded pack |
| Allow Input Monitoring… | Opens the Input Monitoring pane. The item shows only while the permission is missing. |
| Choose pack… | Loads another pack and saves its path |
| Mute | Turns the sounds off and on |
| Volume | Sets the volume to 10, 25, 50, 70, 100, 150 or 200 % |
| Start at login | Adds Clickity to the login items, or removes it |
| Quit Clickity | Stops Clickity |

If a pack does not load, Clickity shows an alert with the reason. If the saved pack does not load at start, Clickity also removes its path from the settings.

Clickity saves the pack path, the volume and the mute state in `~/Library/Application Support/Clickity/settings.txt`. When the default output device changes, the sounds move to the new device at once.

On an M1 Pro with the built-in speakers, the first sound after a pause comes about 37 ms after the key. While the stream runs, a sound comes about 9 ms after the key. Apps that tap the audio of other apps, such as SoundSource, add 200 to 330 ms to the first sound after 4 s or more of silence.

From a terminal:

    Clickity.app/Contents/MacOS/Clickity [PACK.zip] [--volume 0-200]   # start the app with a pack and a volume
    Clickity.app/Contents/MacOS/Clickity PACK.zip --check               # check that the pack loads
    Clickity.app/Contents/MacOS/Clickity PACK.zip --latency             # measure the time from a key to its sound

## Linux
1. Install the ALSA headers, for example `sudo apt install libasound2-dev pkg-config` on Debian and Ubuntu.
2. Build Clickity with `cargo build --release`. The binary is `target/release/clickity`.
3. Add your user to the `input` group with `sudo usermod -aG input $USER`, then log out and in. Each program of a member of the `input` group can read all keystrokes.

Run Clickity from a terminal:

    clickity PACK.zip [--volume 0-200]   # play while you type
    clickity PACK.zip --check            # check that the pack loads
    clickity PACK.zip --demo             # play a few keys, then stay idle

To add a menu entry, copy `clickity` and `installer/linux/clickity-launcher` to a directory in `PATH`. Copy `installer/linux/clickity.desktop` to `~/.local/share/applications`. The launcher asks for the pack once with `zenity` or `kdialog` and saves its path in `~/.config/clickity/pack-path`.

## Resource use
- Clickity waits on the operating system for key events.
- The audio stream pauses 1.5 s after the last sound ends. On Linux, the stream closes 30 s later. On macOS, the paused stream stays open until the default output device changes. A paused stream uses no CPU.
- Clickity keeps only the audio that keys play, as 16-bit samples. It keeps 1 channel when the 2 channels of a sound are the same.
- Clickity reads key events with an event tap on macOS and with evdev on Linux. It uses each key event only to choose a sound.

## Credit
[frypan05](https://github.com/frypan05) wrote Clickity at [frypan05/clickity](https://github.com/frypan05/clickity). This fork keeps the pack loader, the key tables, the mixer and the Linux front end of that project, with changes. The sound pack format comes from [Mechvibes](https://mechvibes.com/).
