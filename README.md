# Clickity

Keyboard sounds from Mechvibes sound pack `.zip` files.

## Idle Memory: <10 MB | Installer Size: <2MB | CPU Usage: <1% (on heavy typing)>

## Download
Get the latest installer from the [Releases page](https://github.com/frypan05/clickity/releases/latest):

| System | File | Direct link |
| --- | --- | --- |
| Linux (Debian, Ubuntu, Mint) | `Clickity-linux-amd64.deb` | [download](https://github.com/frypan05/clickity/releases/latest/download/Clickity-linux-amd64.deb) |

You also need a Mechvibes sound pack `.zip` (do not unzip it).
## Download and load a sound pack

1. Visit [Mechvibes](https://mechvibes.com/) and download a keyboard sound pack compatible with Mechvibes 2 or 3.
2. Keep the pack as a `.zip` file. **Do not extract it.**
3. Load that ZIP in Clickity:
   - **Linux:** Run `clickity "/path/to/your-pack.zip"`.
   - **macOS:** Choose **Choose pack…** in the Clickity menu in the menu bar.

Replace the example path with the location where you saved the downloaded pack. For example:

```sh
clickity "$HOME/Downloads/my-sound-pack.zip"
```

Clickity supports keyboard packs in Mechvibes 2 (`single` and `multi`) and Mechvibes 3 formats. Packs may include press/release sounds and randomized variants.

## macOS
Clickity needs macOS 26 or later.

1. Open the `.dmg` and drag **Clickity** onto **Applications**.
2. Open Clickity and choose your sound pack `.zip`.
3. In the Clickity menu in the menu bar, choose **Allow Input Monitoring…** and turn on Clickity in **System Settings > Privacy & Security > Input Monitoring**. Then choose **Quit & Reopen**.

Clickity has a keyboard icon in the menu bar and no Dock icon. The menu shows the pack name and has these items: Choose pack, Mute, Volume, Start at login and Quit Clickity. If the permission is missing, the icon changes to a warning sign and the menu has the item **Allow Input Monitoring…**. Clickity only listens to keys. It does not record or send typed text.

Apps that tap the audio of other apps, such as SoundSource, add 200 to 330 ms to the first sound after 4 s or more of silence. Without such an app, the first sound after a pause comes about 37 ms after the key on an M1 Pro.

The settings are in `~/Library/Application Support/Clickity/settings.txt`. Keep the pack `.zip` where it is, because Clickity loads it from that path at each start.

From a terminal:

    Clickity.app/Contents/MacOS/Clickity pack.zip --check     # only check that the pack loads
    Clickity.app/Contents/MacOS/Clickity pack.zip --latency   # measure the time from a key to its sound

### Build a signed disk image
`installer/macos/release-local.sh` builds the universal app, signs it with a Developer ID Application certificate and the Hardened Runtime, makes and signs the `.dmg`, notarizes it and staples the ticket. It needs Xcode, the Rust targets `aarch64-apple-darwin` and `x86_64-apple-darwin`, and these environment variables:

| Variable | Value |
| --- | --- |
| `CLICKITY_BUNDLE_ID` | The bundle identifier. Use the same value for every build, or macOS asks for Input Monitoring again after an update. |
| `CLICKITY_NOTARY_PROFILE` | A keychain profile from `xcrun notarytool store-credentials`. |
| `CLICKITY_SIGN_IDENTITY` | Optional. The SHA-1 hash or the name of the signing identity. The default is the only Developer ID Application identity in the keychain. |

The disk image is in `target/release-local/`.

## Linux
1. Install the package: `sudo apt install ./Clickity-linux-amd64.deb`
2. Allow reading the keyboard once: `sudo usermod -aG input $USER`, then log out and in. Note that this lets any program of yours read all keystrokes.
3. Open **Clickity** from your app menu and choose your sound pack `.zip`.

Or from a terminal:

    clickity pack.zip [--volume 70]      # play while you type
    clickity pack.zip --check            # only check that the pack loads

## Why it is light
- Waits on the operating system for keys; nothing polls.
- The audio stream pauses about 1.5 s after the last sound. On Linux it closes after 30 s. On macOS it stays open and paused until the default output device changes.
- Only the audio that keys actually play is kept in memory (16-bit, mono when possible).
- Only listens to the keyboard (event tap / evdev). Nothing is logged, saved or sent.

## Pack formats
Mechvibes 2 (`single` and `multi`, including `-up` release sounds and `{0-4}` random files)
and Mechvibes 3. Keyboard packs only. Keys a pack does not define use the "A" sound.
