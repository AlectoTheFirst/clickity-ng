# Clickity (fork)

Clickity plays the sounds of a Mechvibes keyboard sound pack while you type.

The original code of Clickity is at [frypan05/clickity](https://github.com/frypan05/clickity). This repository is an independent fork of that code. It does not send changes back to the original project.

The fork differs from the original project:

- The fork has no Windows support.
- On macOS, Clickity is a menu bar app with a listen-only event tap. It needs the Input Monitoring permission and no Accessibility permission.
- The macOS app needs macOS 26 or later. The binary is universal for Apple silicon and Intel Macs.
- On macOS, a local script builds, signs and notarizes the app. CI only runs fmt, clippy and the tests on macOS and Linux.
- The fork publishes no releases. The original repository has no license, so the owner of the fork builds the app for their own use.

## Sound packs
1. Download a keyboard sound pack for Mechvibes 2 or 3 from [Mechvibes](https://mechvibes.com/).
2. Keep the pack as a `.zip` file. Do not extract it.
3. Keep the `.zip` where it is. Clickity loads the pack from its saved path at each start.

Clickity reads Mechvibes 2 packs (`single` and `multi`, with `-up` release sounds and `{0-4}` random files) and Mechvibes 3 packs. It reads keyboard packs only. A key press that the pack does not define plays the sound of the "A" key.

## macOS
### Build and install
`installer/macos/release-local.sh` runs the tests, builds the universal app, signs it with a Developer ID Application certificate and the Hardened Runtime, makes and signs the `.dmg`, notarizes it and staples the ticket. Then it does a check of the disk image with `stapler` and `spctl`. The app has no entitlements. The script needs Xcode, the Rust targets `aarch64-apple-darwin` and `x86_64-apple-darwin`, and these environment variables:

| Variable | Value |
| --- | --- |
| `CLICKITY_BUNDLE_ID` | The bundle identifier. Use the same value for every build, or macOS asks for Input Monitoring again after an update. |
| `CLICKITY_NOTARY_PROFILE` | A keychain profile from `xcrun notarytool store-credentials`. |
| `CLICKITY_SIGN_IDENTITY` | Optional. The SHA-1 hash or the name of the signing identity. The default is the only Developer ID Application identity in the keychain. |

The disk image is `target/release-local/Clickity-<version>.dmg`.

1. Open the `.dmg` and drag Clickity onto Applications.
2. Open Clickity. If no pack is saved, Clickity asks for a pack `.zip`.
3. In the Clickity menu in the menu bar, choose **Allow Input Monitoring…** and turn on Clickity in **System Settings > Privacy & Security > Input Monitoring**. Then choose **Quit & Reopen**. macOS 27 shows no prompt for this permission.

### Use
Clickity has an icon in the menu bar and no Dock icon. The icon is a keyboard when Clickity has the permission and a loaded pack. Else the icon is a warning sign.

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

Clickity saves the pack path, the volume and the mute state in `~/Library/Application Support/Clickity/settings.txt`. A change of the default output device moves the sounds to the new device at once.

The first sound after a pause comes about 37 ms after the key on an M1 Pro with the built-in speakers. While the stream runs, a sound comes about 9 ms after the key. Apps that tap the audio of other apps, such as SoundSource, add 200 to 330 ms to the first sound after 4 s or more of silence.

From a terminal:

    Clickity.app/Contents/MacOS/Clickity [PACK.zip] [--volume 0-200]   # start the app, optionally with a pack and a volume
    Clickity.app/Contents/MacOS/Clickity PACK.zip --check               # check that the pack loads
    Clickity.app/Contents/MacOS/Clickity PACK.zip --latency             # measure the time from a key to its sound

## Linux
1. Install the ALSA headers, for example `sudo apt install libasound2-dev pkg-config` on Debian and Ubuntu.
2. Build Clickity: `cargo build --release`. The binary is `target/release/clickity`.
3. Allow reading the keyboard once: `sudo usermod -aG input $USER`, then log out and in. This lets each program of your user read all keystrokes.

Run it from a terminal:

    clickity PACK.zip [--volume 0-200]   # play while you type
    clickity PACK.zip --check            # check that the pack loads
    clickity PACK.zip --demo             # play a few keys, then stay idle

For a menu entry, copy `clickity` and `installer/linux/clickity-launcher` to a directory in `PATH`, and `installer/linux/clickity.desktop` to `~/.local/share/applications`. The launcher asks for the pack once with `zenity` or `kdialog` and saves its path in `~/.config/clickity/pack-path`.

## Resource use
- Clickity waits on the operating system for key events. It does not poll.
- The audio stream pauses 1.5 s after the last sound ends. On Linux it closes 30 s later. On macOS it stays open and paused until the default output device changes. A paused stream uses no CPU.
- Clickity keeps only the audio that keys play, as 16-bit samples. It keeps 1 channel when the 2 channels of a sound are the same.
- Clickity only listens to the keyboard, with an event tap on macOS and evdev on Linux. It does not record, save or send typed text.

## Credit
[frypan05](https://github.com/frypan05) wrote Clickity at [frypan05/clickity](https://github.com/frypan05/clickity). This fork keeps the pack loader, the key tables, the mixer and the Linux front end of that project, with changes. The sound pack format comes from [Mechvibes](https://mechvibes.com/).
