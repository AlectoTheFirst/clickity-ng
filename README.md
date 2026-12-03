# Clickity

Play keyboard sounds while you type with compatible Mechvibes sound packs.
## Installer size: 1.8mb | Idle memory usage: <10mb


## Get Clickity

Download the installer for your platform from the [latest Clickity release](https://github.com/frypan05/clickity/releases/latest):

| Platform | Download |
| --- | --- |
| Windows 64-bit | `Clickity-windows-x64.msi` |
| Linux x86-64 | `Clickity-linux-amd64.deb` |
| macOS (Apple silicon and Intel) | `Clickity-macos-universal.pkg` |

## Download and load a sound pack

1. Visit [Mechvibes](https://mechvibes.com/) and download a keyboard sound pack compatible with Mechvibes 2 or 3.
2. Keep the pack as a `.zip` file. **Do not extract it.**
3. Load that ZIP in Clickity:
   - **Windows:** Open Clickity from the Start menu and choose **Choose ZIP**. Clickity remembers the pack location, so leave the ZIP where it is.
   - **Linux:** Run `clickity "/path/to/your-pack.zip"`.
   - **macOS:** Run `clickity "/path/to/your-pack.zip"` in Terminal.

Replace the example path with the location where you saved the downloaded pack. For example:

```sh
clickity "$HOME/Downloads/my-sound-pack.zip"
```

Clickity supports keyboard packs in Mechvibes 2 (`single` and `multi`) and Mechvibes 3 formats. Packs may include press/release sounds and randomized variants.

## Platform notes

### Windows

Install the MSI, then select a ZIP in the app. Use Clickity's tray icon near the clock for mute, volume, startup, and quit options. Sounds are not captured from elevated administrator windows.

### Linux

Install the package:

```sh
sudo apt install ./Clickity-linux-amd64.deb
```

Reading key presses requires access to the `input` group:

```sh
sudo usermod -aG input "$USER"
```

Log out and back in for the group change to take effect. **Input-group access allows programs running as your user to read keyboard events.**

### macOS

Install the universal package:

```sh
sudo installer -pkg Clickity-macos-universal.pkg -target /
```

Allow the app that launches Clickity (such as Terminal) under **System Settings → Privacy & Security → Accessibility**, then run the command above with your ZIP path. Clickity needs this permission to hear system-wide key presses.

## Sound-pack credit

Sound packs are provided by [Mechvibes](https://mechvibes.com/). Clickity is an independent player and does not bundle sound packs; download packs from Mechvibes and follow their usage terms.

## Build from source

```sh
cargo build --release
cargo test --release
```

Linux builds need `libasound2-dev` and `pkg-config`. macOS builds need Xcode Command Line Tools.
