# Fixable

PC Care for Windows 10/11(x64) made using Rust, Tauri 2 and TypeScript.

**[Download Fixable for Windows](https://github.com/Aidenthebest6789/Fixable/releases/latest/download/Fixable-Setup.exe)**

[Releases](https://github.com/Aidenthebest6789/Fixable/releases) · [Security](SECURITY.md) · [Code signing policy](CODE-SIGNING-POLICY.md) · [Privacy](PRIVACY.md) · [MIT License](LICENSE).

## Features

- Dashboard - Live CPU, Disk, Network
- Cleanup - Preview before deleting
- Storage - Read only, Duplicate Finder
- App Management - Start-up Items, Processes, Programs
- System Repair - Allowed list of Windows repair tools with logs
- Updates - Verified against official github releases

No Telemetry, background service or autostart.

## To Install

1. Download the installer. (Always the latest published stable version)
2. Close Fixable if it’s running.
3. Run the installer and agree to the terms and Windows Admin prompt.
4. Start Fixable from the start menu.

You do not need any dev tools just the Microsoft Edge WebView2 Evergreen runtime which windows should have but if not you can get it from the [releases](https://github.com/Aidenthebest6789/Fixable/releases) page.

Windows might give you an unknown publisher, SmartScreen or UAC prompt. Do not ignore warnings for something you did not download.

### Repair or uninstall

Close down Fixable then go to **Start > Fixable - Uninstall or Repair**

- **Repair Fixable** looks at the exe’s, term’s and maint-logo’s and their recovery versions against the build-time SHA-256 hash and if it finds a good one it will replace the bad one. If none match it will tell you where to get the latest version. It won’t download anything, fix windows or reset any of your settings.
- **Uninstall Fixable** removes the application. Make sure to re-enable any start-up items that you have disabled if you want them back.

The recovery copy takes up roughly the same amount of space as the actual application.

## How Fixable works

### Permissions and Privacy

Fixable runs as a normal user. Some of the repair, drive-health and update helpers need Windows UAC permission but Fixable does not bypass this. There is no general elevated shell.

The settings and some limited history is kept in local WebView2 storage. The repair output is kept in memory and not uploaded.

### Dashboard

Every 3 seconds while the dashboard is visible and selected. The disk card shows the capacity and what windows reports for read/write speeds. Network is the total. The first sample for cpu and network is not shown.

### Cleanup and Storage

Only recognised temp and http cache files that are old in certain folders will be cleaned up. No AppData or Windows wide searching.

Reparse points, changed files, Hard Links and Locked Files are ignored. The delete is based upon the windows id and handle of the file.

Recycle bin is readonly - Windows deals with the deletion. The duplicate search does not change any files. It just finds dupes which are sha-256 matches.

You can scan within the Downloads, Desktop, Documents, Pictures, Music or Videos folders. When you start the scan, it stops at 100,000 entries or 5,000 results and lets you know. Cancelled scans cannot be deleted.

### App Management

- **Start Up** - Lists Run Registry Keys and Start-up Folders. The supported Reg Entries can be disabled and re-enabled. Manage Start-up Folders, Scheduled Tasks and Packaged Apps via Windows Settings.
- **Process** - Sampled on-demand and only those that are eligible to be killed off in your session.
- **Programs** - Validated Machine-wide MSI’s can have their Uninstall Dialog opened. Use Windows Settings for all others.

Note that Fixable does not clean the registry and will not execute any string based Registry commands.

### System repair

The repair commands call the windows system executable’s by their absolute path, not via a shell string. Confirmation is required. The output is shown in the apps console and the app stops you from closing the window whilst running a command.

- **SFC** - Can scan /verify a particular windows file. The result can be extracted from `CBS.log` and put on the desktop (without overwrite). See [here](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/sfc).
- **DISM** - Local sources need to be a matching mounted windows image or `sources\sxs`. No direct wim index syntax.
- **chkdsk** `/f /r` does not do the dismount and reboot. If the volume is locked then schedule it using the windows tools or use the windows recovery. See [here](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/chkdsk).
- **bootrec** - Only for information purposes as it needs the Windows RE and could affect booting. Try startup repair and make sure you have a backup and bitlocker recovery key.

### Updates

By default auto-update checks are turned off. The app will just read the release info when it’s visible. Nothing gets installed until you click **Install update**.

Prior to doing the install Fixable makes sure the release is immutable and does some other checks like checking the version, asset names and urls, sha256 and the manifest. Then it does the same check on the installer itself before running it and then restarts. If the release was mutable or any of the checks failed the update will be rejected.

For builds that have an update key there needs to be a valid RSA signature on the update manifest. This is different to Authenticode and stops someone from hacking your GitHub account and releasing something bad.

If the installer terms have changed you will need to agree to them before the files get replaced. If the installer fails just start Fixable up again or run the installer again.

### Code signing

The SignPath signing will remain disabled until the SignPath foundation approves the project and configures it. The signing does not imply any SmartScreen reputation or UAC bypass.

## Development

### Setup

Install:

- Node.js (LTS)
- Rust (stable MSVC)
- Visual Studio 2022 Build Tools (**Desktop development with C++**, Windows SDK)
- Microsoft Edge WebView2 Runtime

See the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

In a **non-administrator** PowerShell (in the root of the project):

```powershell
rustup default stable-msvc
npm ci
cargo run
```

- First build needs an internet connection.
- `cargo run` will build and embed the front-end. There is no vite server or live-reload. Restart after making changes. `npm run dev` does the same thing.
- The VS Code task **Fixable: Run (Cargo)** runs the app.
- Developer builds do not get any updates. Check updates on the installed version.
- Do not put a dev server on the net, and only develop in trusted folders.

The `Cargo.toml` and `Cargo.lock` in the root define the workspace (lock file resolves tauri@2.13.1). Builds go into `src-tauri/target`.

### Checks

```powershell
cargo check --locked
cargo test --locked
npm run check
```

The rust typecheck and front-end prod build passed on linux. The windows runtime, installer and native-integration tests need to be done on windows (see [TESTING.md](TESTING.md)). Do not release until these pass.

For perf checks do a release build and use task manager to track the cpu and mem usage of the fixable and webview2 process for 2 mins (repeat when minimised). Under 1% idle cpu is the goal (not yet tested).

### Build the installer

This requires Inno Setup 6.3+.

```powershell
winget install --id JRSoftware.InnoSetup -e
powershell -NoProfile -ExecutionPolicy Bypass -File .\build-installer.ps1
```

The version is taken from `scripts/version.mjs`. The output (`Fixable-Setup.exe`, the manual zip, `Release note.md`, `latest.json`) will be put into `release-dist/`. If the build succeeds then the previous versions are overwritten. Otherwise the files are left untouched.

Please review the `installer/Terms-of-Service.txt` before distribution. This is a draft and not legal advice.

## Publishing releases

### One-time setup

Make sure the repo is public (check for secrets/ personal files). Then enable **Settings -> General -> Releases -> Enable release immutability** or use:

```powershell
gh auth login --hostname github.com --git-protocol https --web
gh auth setup-git
gh api --method PUT -H "X-GitHub-Api-Version: 2026-03-10" repos/Aidenthebest6789/Fixable/immutable-releases
```

This just means future releases will be immutable. Be sure to protect your GH account/ main branch and have a safe copy of your current RSA key. Follow the [SignPath setup guide](docs/SIGNPATH-SETUP.md).

### Publish an Update

1. Edit the `Release note.md` to have a short list of what actually changed (no need for github compare links). This file is seen in the app, the zip and the Github release.

Run

```powershell
.\update.ps1 "Describe your changes"
```

This will check the visibility and immutability before pushing the tag (and the source is validated by Github actions). If Signpath is used the app, uninstaller and installer will be built and signed there (with manual approval).

#### Release Assets

| File            | Description                      |
|-----------------|----------------------------------|
| `Fixable-Setup.exe` | Public download                  |
| `Fixable-Setup-vX.Y.Z.exe` | For clients that have been installed    |
| `Fixable-vX.Y.Z.zip`   | For manual downloads             |
| `latest.json`       | Update manifest                  |
| `latest.json.sig`   | The signature of the manifest (needed if the key is pinned) |
| `Release-note.md`   | The release notes                |

Test this on a windows vm by installing an old version and then updating to the new version from within fixable.

<details><summary>Advanced Publishing Commands</summary>

Push the changes and release the current version if the tag does not exist yet.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\update-github.ps1 "Describe your changes"
powershell -NoProfile -ExecutionPolicy Bypass -File .\release.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\release.ps1 patch -Wait
```

</details>

## Migrating from older versions

<details>
<summary>For users of the original NSIS installer/old signed-only updater</summary>

Old signed-only clients won’t be able to update themselves. Please finish any repairs, close fixable and uninstall it from windows **installed apps**. Then install the latest version manually. The new installer puts itself in a fixed location under 64-bit program files and provides a start menu shortcut and an option for a desktop shortcut.

</details>

<details>
<summary>Maintainers moving from the old updater</summary>

Please remove the following:

- `setup-updater.ps1`
- `scripts/check-updater-config.mjs`
- `scripts/package-signed-release.ps1`
- `src-tauri/examples/verify_update.rs`
- `src-tauri/Cargo.lock`

Keep the top level `Cargo.lock`, `release.ps1`, `update-github.ps1` and `tauri.conf.json`. Backup the old signing key if needed. This new process does not require the old signing keys.

</details>