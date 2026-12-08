# Installing MediaChips

Pre-built installers are published on [GitHub Releases](https://github.com/fupdec/mediaChips/releases/latest).

| Platform | File |
|----------|------|
| macOS | `MediaChips.v<version>.Mac.arm64.dmg` / `MediaChips.v<version>.Mac.x64.dmg` — signed with Developer ID and notarized by Apple (releases after 2.2.0) |
| Windows | `MediaChips.v<version>.Windows.Installer.exe` (NSIS installer) |
| Linux | `MediaChips.v<version>.Linux.AppImage` |

### Verify your download

Questions about safety, code signing and what the app sends over the network: [Security and privacy](docs/security-and-privacy.md).

Every release is built by GitHub Actions from the tagged commit of this repository, and each release includes `SHA256SUMS.txt`.

```bash
# Linux
sha256sum -c SHA256SUMS.txt --ignore-missing
# macOS
shasum -a 256 -c SHA256SUMS.txt --ignore-missing
```

```powershell
# Windows (compare the result with the matching line in SHA256SUMS.txt)
Get-FileHash .\MediaChips.v<version>.Windows.Installer.exe -Algorithm SHA256
```

To confirm the file was built from this repository, install the [GitHub CLI](https://cli.github.com/) and run:

```bash
gh attestation verify <downloaded-file> --repo fupdec/mediaChips
```

Releases published before this was added do not include checksums or build attestations.

### In-app auto-update (desktop)

NSIS (Windows), ZIP (macOS), and AppImage (Linux) builds support automatic updates inside the app:

1. Open **Settings → About**.
2. Enable **Check for updates at startup** (enabled by default).
3. When a new release is published on GitHub, the app offers to download and install it.

**macOS:** releases after 2.2.0 are signed with a Developer ID, so they update in place. Version 2.2.0 and earlier are ad-hoc signed: macOS blocks installing an update over them, so the app offers **Download DMG** instead. Install the next version from the DMG once; updates after that happen inside the app.

Portable Windows builds and development builds do not support in-app auto-update — download a new installer from [Releases](https://github.com/fupdec/MediaChips/releases/latest) instead.

To build from source, see [README.md](./README.md).

---

## Before upgrading an existing installation

Close MediaChips and copy the entire data folder to a separate location **outside the installation and library folders** before installing a new version. Include the configuration, databases, media assets and backups. Keep the previous installer until the upgraded copy has been checked.

For old 0.12-era installations, test the upgrade on a copy first. Do not remove the old installation or its data while checking the import. Portable builds keep their configuration beside the executable; installed builds use the operating system's application data folder. Switching between these builds can open a different profile.

A backup stored only inside the library is not an independent copy. Verify that the external copy opens or restores before replacing your working installation.

## macOS

> **Signed and notarized:** releases after 2.2.0 are signed with an Apple Developer ID and notarized by Apple. On first launch macOS only asks the usual "downloaded from the internet" question — no "unidentified developer" or "damaged" warnings, and no right-click or Terminal steps.

### Install

1. Download the DMG for your Mac:
   - Apple Silicon (M1/M2/M3/M4): `MediaChips.v<version>.Mac.arm64.dmg`
   - Intel: `MediaChips.v<version>.Mac.x64.dmg`
2. Open the DMG and drag **MediaChips** to **Applications**.
3. Open **MediaChips** from **Applications** and confirm **Open** in the first-launch dialog.

To check the signature yourself:

```bash
spctl --assess --type execute --verbose /Applications/MediaChips.app
# expected: accepted, source=Notarized Developer ID
```

### Older releases (2.2.0 and earlier)

These builds are **ad-hoc signed** and not notarized, so macOS warns that the developer cannot be verified. Install a newer release if you can. If you need an older one:

1. After copying it to Applications, **right-click** (or Control-click) **MediaChips** and choose **Open**, then click **Open** again. A plain double-click the first time does not offer the **Open** button.
2. Or allow it in **System Settings → Privacy & Security → Open Anyway**.
3. If the app still won't open, remove the quarantine flag:

```bash
xattr -rd com.apple.quarantine /Applications/MediaChips.app
open /Applications/MediaChips.app
```

| What you see | Cause | Fix |
|--------------|-------|-----|
| **"cannot be opened because the developer cannot be verified"** | Release 2.2.0 or earlier, not notarized | Right-click → **Open**, or **Open Anyway** in Privacy & Security |
| **"is damaged and can't be opened"** / **Move to Trash** | Download quarantine on a very old unsigned build | Remove quarantine (`xattr` above) or install a newer release |

### Security

You can verify the application yourself:

- Source code: [github.com/fupdec/mediaChips](https://github.com/fupdec/mediaChips)
- All code is publicly auditable
- No telemetry or data collection

---

## Windows

1. Download the installer or portable build from [Releases](https://github.com/fupdec/mediaChips/releases/latest).
2. Run the installer and follow the setup wizard, **or** extract/run the portable executable.
3. If SmartScreen warns about an unknown publisher, choose **More info** → **Run anyway** (the build is not code-signed with a commercial certificate).

---

## Linux

1. Download the `.AppImage` from [Releases](https://github.com/fupdec/mediaChips/releases/latest).
2. Make it executable:

```bash
chmod +x MediaChips-*.AppImage
./MediaChips-*.AppImage
```

### Linux: the window is blank, black or the app closes right after start

Try these in order and note which one helps; then attach the log (see below) to your report.

```bash
# 1. Software rendering (graphics driver problems, e.g. Nvidia)
MEDIA_CHIPS_DISABLE_GPU=1 ./MediaChips-*.AppImage

# 2. Force X11 instead of Wayland
./MediaChips-*.AppImage --ozone-platform=x11

# 3. AppImage sandbox errors ("chrome-sandbox", "SUID sandbox helper")
./MediaChips-*.AppImage --no-sandbox
```

`--no-sandbox` turns off a Chromium security feature, so use it only if option 3 is the one that fixes the start.

### Where the logs are

Open **Settings → About → Diagnostic logs** to read, copy or download them. If the app does not start far enough to open Settings, the files are in the data folder (on Linux usually `~/.config/MediaChips/logs/`): `server.log` for the background server and `main.log` for the desktop shell. Please include `XDG_SESSION_TYPE` (`echo $XDG_SESSION_TYPE`) and your graphics driver (`nvidia-smi` or `glxinfo -B`) when reporting a Linux problem.

---

## Troubleshooting (macOS)

### "MediaChips is damaged and can't be opened"

Current releases are notarized and should not show this. It means you are using an old unsigned build, or the app was modified after download:

```bash
xattr -rd com.apple.quarantine /Applications/MediaChips.app
codesign --force --deep --sign - /Applications/MediaChips.app
open /Applications/MediaChips.app
```

If that does not help, download the latest release. Do not run these commands on a current release: re-signing ad-hoc removes its Developer ID signature, and in-app updates stop working.

### App won't open

For releases 2.2.0 and earlier:

1. Open **System Settings** → **Privacy & Security**.
2. Scroll to **Security**.
3. Click **Open Anyway** next to MediaChips.

### Still not working

Remove the app and install again:

```bash
sudo rm -rf /Applications/MediaChips.app
```

Then redownload from [GitHub Releases](https://github.com/fupdec/mediaChips/releases/latest) and follow the installation steps above.

---

## Need help?

- [GitHub Issues](https://github.com/fupdec/mediaChips/issues)
- [GitHub Discussions](https://github.com/fupdec/mediaChips/discussions)
- [Discord](https://discord.gg/dEQPper2yu)
- [Reddit](https://reddit.com/r/mediachips/)
