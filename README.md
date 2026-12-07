# Clickity

Clickity plays the sounds of a Mechvibes keyboard sound pack while you type. It runs on macOS 26 or later and on Linux.

## Sound packs
1. Download a keyboard sound pack for Mechvibes 2 or 3 from [Mechvibes](https://mechvibes.com/).
2. Keep the pack as a `.zip` file. Do not extract it.
3. Keep the `.zip` where it is. Clickity loads the pack from that path at each start.

Clickity reads Mechvibes 2 packs (`single` and `multi`, with `-up` release sounds and `{0-4}` random files) and Mechvibes 3 packs. It reads keyboard packs only. A key that the pack does not define plays the sound of the "A" key.

## macOS
### Build and install
`installer/macos/release-local.sh` builds the universal app, signs it with a Developer ID Application certificate and the Hardened Runtime, makes and signs the `.dmg`, notarizes it and staples the ticket. It needs Xcode, the Rust targets `aarch64-apple-darwin` and `x86_64-apple-darwin`, and these environment variables:

| Variable | Value |
| --- | --- |
| `CLICKITY_BUNDLE_ID` | The bundle identifier. Use the same value for every build, or macOS asks for Input Monitoring again after an update. |
| `CLICKITY_NOTARY_PROFILE` | A keychain profile from `xcrun notarytool store-credentials`. |
| `CLICKITY_SIGN_IDENTITY` | Optional. The SHA-1 hash or the name of the signing identity. The default is the only Developer ID Application identity in the keychain. |

The disk image is in `target/release-local/`.

1. Open the `.dmg` and drag Clickity onto Applications.
2. Open Clickity and choose your sound pack `.zip`.
3. In the Clickity menu in the menu bar, choose **Allow Input Monitoring…** and turn on Clickity in **System Settings > Privacy & Security > Input Monitoring**. Then choose **Quit & Reopen**.

### Use
Clickity has a keyboard icon in the menu bar and no Dock icon. The menu shows the pack name and has these items: Choose pack, Mute, Volume, Start at login and Quit Clickity. If the permission is missing, the icon changes to a warning sign and the menu has the item **Allow Input Monitoring…**.

The settings are in `~/Library/Application Support/Clickity/settings.txt`.

Apps that tap the audio of other apps, such as SoundSource, add 200 to 330 ms to the first sound after 4 s or more of silence. Without such an app, the first sound after a pause comes about 37 ms after the key on an M1 Pro.

From a terminal:

    Clickity.app/Contents/MacOS/Clickity pack.zip --check     # check that the pack loads
    Clickity.app/Contents/MacOS/Clickity pack.zip --latency   # measure the time from a key to its sound

## Linux
1. Install the ALSA headers, for example `sudo apt install libasound2-dev pkg-config` on Debian and Ubuntu.
2. Build Clickity: `cargo build --release`. The binary is `target/release/clickity`.
3. Allow reading the keyboard once: `sudo usermod -aG input $USER`, then log out and in. This lets each program of your user read all keystrokes.

Run it from a terminal:

    clickity pack.zip [--volume 70]      # play while you type
    clickity pack.zip --check            # check that the pack loads

`installer/linux/clickity-launcher` and `installer/linux/clickity.desktop` add a menu entry that asks for the pack once and saves its path.

## Resource use
- Clickity waits on the operating system for key events. It does not poll.
- The audio stream pauses about 1.5 s after the last sound. On Linux it closes after 30 s. On macOS it stays open and paused until the default output device changes.
- Clickity keeps only the audio that keys play, as 16-bit samples, and mono when the pack allows it.
- Clickity only listens to the keyboard, with an event tap on macOS and evdev on Linux. It does not record, save or send typed text.
