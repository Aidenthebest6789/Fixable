# Fixable

Windows 10/11 x64 PC care, built with Rust, Tauri 2 and TypeScript. Includes the dashboard, cleanup, storage, app management, system repair, local settings and GitHub update checks. The lockfile resolves Tauri 2.13.1.

## Download Fixable

**[Download Fixable for Windows](https://github.com/Aidenthebest6789/Fixable/releases/latest/download/Fixable-Setup.exe)**

The public installer always downloads the latest successfully published stable release. Windows 10/11 x64 users do not need the source code, GitHub CLI, Rust, Node.js, VS Code or a development server. Close Fixable if it is running, run the installer, accept the terms and approve the standard Windows administrator prompt, then launch Fixable from Start. Microsoft Edge WebView2 Evergreen Runtime is required; if it is missing, install the runtime before retrying Setup.

See [Releases](https://github.com/Aidenthebest6789/Fixable/releases) for version history, release notes and manual ZIP downloads. Review the release download and Windows publisher warning before running the installer. The installer and in-app update checks depend on public, immutable GitHub releases, not your development computer.

For the website, use that same permanent URL as the download button's link. No per-version website link changes or installer hosting on your own computer are required.

## Code signing policy

[Code signing policy](CODE-SIGNING-POLICY.md) · [Desktop app privacy policy](PRIVACY.md) · [MIT License](LICENSE)

For maintainers: [SignPath setup and release process](docs/SIGNPATH-SETUP.md). The SignPath integration stays inactive until the Foundation approves the project and the maintainer configures it. A signature does not guarantee SmartScreen reputation or bypass Windows UAC.

The rest of this README is for building or publishing Fixable from its source.

## Setup on Windows
Install Node.js LTS, Rust stable MSVC, Visual Studio 2022 Build Tools (Desktop development with C++, Windows SDK), and Microsoft Edge WebView2 Runtime. See https://v2.tauri.app/start/prerequisites/.
Open the project root in VS Code and use a normal (non-administrator) PowerShell. Fixable’s normal UI runs without elevation; selected privileged maintenance, drive-health, and update helpers request standard Windows UAC approval. Fixable does not bypass UAC.

```powershell
rustup default stable-msvc
npm ci
cargo run
```

Run `cargo run` from the project root or src-tauri. Cargo builds TypeScript and embeds its frontend files, without starting a separate Vite server. Unchanged assets are cached; close the app and run again after source changes. Live reload is disabled. `npm run dev` also launches Cargo with embedded assets. Saving files cannot change a running executable; restarting a developer build compiles local changes. To test GitHub-only updates, launch the installed Start menu copy, not Cargo.

The root Cargo.toml and Cargo.lock now define the workspace. The old src-tauri/Cargo.lock is obsolete and ignored; the Git push helper removes it from tracking when you confirm your first push. The target directory stays at src-tauri/target so installer paths are unchanged.

Run `cargo check --locked`, `cargo test --locked`, and `npm run check` from the root. The first build needs internet. The VS Code task **Fixable: Run (Cargo)** also launches the app.

## Performance
No service or auto-start. Dashboard samples every 3 seconds only while visible and selected. Disk card shows capacity and Windows-reported read/write rates; network rates are aggregate. First CPU/network sample is not displayed as a value. To measure: build release, open Task Manager (Ctrl+Shift+Esc), expand Fixable and WebView2 processes; wait 30 seconds and record CPU/memory over 2 minutes, then minimize and repeat. <1% idle CPU is a target, not a tested guarantee.

## Status
The Windows-target Rust type-check and frontend production build passed in Linux; actual Windows runtime, installer creation and native integration tests require Windows. See TESTING.md.

## Stage 2: file safety
Cleanup uses a preview, explicit selection and confirmation. Only stale, recognized temporary and HTTP cache filenames in allowed roots are eligible. Reparse points, changed files, hard links and locked files are rejected; Windows file identity and handle-based deletion avoid a second path lookup. Results are paged to limit rendering cost. No broad AppData or Windows scanning. Recycle Bin preview is read-only and the native Recycle Bin manages actual removal, rather than clearing unseen items. Storage is read-only; duplicate groups are SHA-256 matches, not a recommendation to remove files. The folder picker offers existing, non-linked Downloads (recommended), Desktop and Documents paths from the current user profile. If Downloads is unavailable, the first available preset is recommended; custom input supports existing folders within Downloads, Desktop, Documents, Pictures, Music or Videos. No scan starts when selecting a folder. Scan caps: 100,000 examined entries and 5,000 results; results indicate truncation. Cancel stops traversal/hash processing; cancelled results cannot be deleted.

## Stage 3: manage apps
Startup manager lists per-user and machine Run registry keys and Startup folders. Enable/disable moves supported values to a Fixable backup key in the same registry hive/view; conflicting names are rejected. Startup folders, scheduled tasks, disabled StartupApproved entries and packaged apps are managed in Windows Settings. No registry cleaning. Restore entries before uninstalling Fixable if desired. Processes are sampled on demand; ending is limited to eligible same-session applications, checks creation time and path on the process handle and requires confirmation. Installed desktop programs are enumerated from uninstall registry keys, with direct MSI uninstall dialog for validated machine MSI product IDs; non-MSI and Store programs use Windows Settings. Fixable never executes arbitrary registry command strings.

## Stage 4: System Repair
Commands are allowlisted Rust process invocations using absolute Windows system executable paths, not shell strings. Stdout and stderr are captured separately and decoded for the in-app console; copy the command and full captured output. No separate CMD window. Changes require confirmation. Commands may consume CPU/disk/network while actively running; they are not background services or started automatically. The app blocks accidental normal window close while a command is running, and does not force-cancel servicing/disk repairs. Windows may run native dialogs for Settings/MSI operations.

SFC specific files use /scanfile= and /verifyfile= with an existing file within Windows. Extract SFC results runs findstr against CBS.log (no shell redirection), then offers explicit export to the default Desktop path without overwriting. DISM local source accepts a matching mounted Windows or sources\\sxs directory; direct WIM index syntax is not implemented. CHKDSK /f /r declines dismount/restart scheduling prompts; on a locked system volume use Windows recovery or schedule with Windows tools separately. Bootrec commands are recovery guidance only because they require WinRE and can affect bootability. Use Windows Startup Repair first; use the correct repair for your boot configuration and keep a backup/BitLocker recovery key. Sources: https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/sfc and https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/chkdsk .

## Custom GitHub updater and Inno Setup releases

Official public repository: https://github.com/Aidenthebest6789/Fixable

Fixable checks stable GitHub releases in the existing Software updates page. Checking for updates only retrieves release metadata. Clicking Install update downloads the custom Inno Setup installer after checking the release's immutability, exact asset names/URLs, version, required GitHub SHA-256 digests and custom manifest. It verifies the staged installer again before starting it from the fixed Program Files installation. Fixable exits and the installer waits for its instance lock to clear, replaces the executable and relaunches it. No browser, background service or arbitrary download URL is used. Optional automatic checks are off by default for new settings. A separate pinned RSA update manifest key protects installed clients; SignPath Authenticode is additional protection for Windows executable files.

This is GitHub/TLS and hash-based verification, NOT a publisher code signature. It intentionally refuses mutable releases and missing/mismatched digests. A compromised GitHub account or workflow could still publish a malicious *new* release. Protect your GitHub account and main branch. Windows may show Unknown Publisher, SmartScreen or UAC; never bypass warnings for an untrusted download. Developer builds do not execute updates.

### One-time repository setting (for SignPath, also follow the setup guide)

GitHub repository Settings > General > Releases > Enable release immutability. Published immutable release assets and their tags cannot be replaced; this only affects future releases. For a command-line alternative with repository admin permissions:

```powershell
gh auth login --hostname github.com --git-protocol https --web
gh auth setup-git
gh api --method PUT -H "X-GitHub-Api-Version: 2026-03-10" repos/Aidenthebest6789/Fixable/immutable-releases
```

Keep the repo public. End users do not need a private key, GitHub CLI or SignPath account. Maintainers must preserve the existing local RSA private key; SignPath uses its own protected certificate.

### Migration from the older signed updater

After applying the changed-files patch, remove these obsolete project files if present:

- setup-updater.ps1
- scripts/check-updater-config.mjs
- scripts/package-signed-release.ps1
- src-tauri/examples/verify_update.rs
- src-tauri/Cargo.lock (the root Cargo.lock is the authoritative workspace lock)

Do not remove the root Cargo.lock, release.ps1, update-github.ps1, or tauri.conf.json. Keep a backup of any previous signing key if older releases were published. Old signing secrets are unused by the new workflow; you can remove them if you no longer use that updater.

If the original NSIS Fixable is installed, finish any active repair, close it, uninstall it using Windows Installed apps and manually install the first Inno Setup release. Old signed-only clients cannot migrate automatically. The new installer uses a fixed protected location under 64-bit Program Files, which must not be redirected. It creates a Start menu shortcut and offers an optional desktop shortcut, with no auto-start. WebView2 Evergreen Runtime is required; Windows usually includes it. Setup prompts to obtain it separately if missing.

### Installer terms and maintenance

The installer uses Fixable's existing orange/navy artwork, a larger native wizard, and a dedicated Terms of Service page. Edit `installer/Terms-of-Service.txt` before distributing; this is a publisher-review draft, not legal advice. The user must scroll to the bottom and check the consent box. Setup records the SHA-256 of the accepted terms in the machine's installation registry key. In-app silent updates with unchanged terms proceed as before; an update with new or previously unaccepted terms shows a consent dialog before replacing files. Cancelling leaves the old installation intact. A noninteractive installation with no prior matching agreement must be run interactively.

Start > **Fixable - Uninstall or Repair** opens a branded maintenance dialog directly. Close Fixable first. Choose **Repair Fixable** to check the installed executable, terms and maintenance logo and their local recovery copies against the exact build-time SHA-256 hashes. A verified recovery copy can restore a missing or damaged installed file, and a verified installed file can restore its recovery copy. If neither matches, repair reports the failure and points to the official latest installer. It does not download or execute untrusted files, repair Windows itself, or reset user settings. The recovery copy consumes roughly one additional executable's worth of disk space, with no background service or constant scanning. Choose **Uninstall Fixable** for normal removal, or Cancel to leave everything unchanged. Windows controls its own Start right-click Uninstall action; the dedicated shortcut bypasses that Settings route without modifying Windows.

Fresh installations do not automatically launch Fixable, avoiding the previous elevation error at the end of Setup. Start Fixable normally from its shortcut. The existing in-app updater and its verified installer restart path remain in place. For the latest published stable installer, distribute this permanent link:

https://github.com/Aidenthebest6789/Fixable/releases/latest/download/Fixable-Setup.exe

### Local development and installer

```powershell
npm ci
cargo run
```

For building the custom installer locally, install Inno Setup 6.3+ (if not already installed):

```powershell
winget install --id JRSoftware.InnoSetup -e
powershell -NoProfile -ExecutionPolicy Bypass -File .\build-installer.ps1
```

This automatically uses the current version checked by `scripts/version.mjs`, builds the x64 release binary, and passes that version to Inno Setup (including the installer's Windows version resource). The generated installer is always `release-dist/Fixable-Setup.exe`. Re-run the same command to replace previous generated release assets after a successful build; old version-suffixed local installers and older generated ZIPs are retired. Unrelated output files are preserved. Save older installer builds elsewhere if you need an archive. A failed compilation leaves the previous output unchanged.

Local output: `Fixable-Setup.exe`, the current version's manual ZIP, `Release note.md` and `latest.json`. The manifest intentionally refers to a versioned compatibility copy that GitHub Actions stages only when preparing publication, so existing installed versions can continue updating.

### Write release notes

Edit `Release note.md` in the project root before each publish. Use a short list of actual changes, without generated GitHub compare links. The file is embedded into the app for offline installed-version notes, included in the manual ZIP, and used as the GitHub release description (SignPath releases append the signing/privacy policy links). The public release also includes it under the URL-safe name `Release-note.md`. When the app checks for a newer release, its Software updates page shows the published notes instead of opening a browser.

### Publishing updates

After initially connecting your public repository and setting release immutability, edit `Release note.md` and run this regular one-command update:

```powershell
.\update.ps1 "Describe your changes"
```

Your computer can be turned off after the release is successfully published; GitHub serves the release assets to users. If the repo is private, the publishing script refuses it. Review the repository for secrets or personal files before making it public. The separate commands below are still available for advanced use:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\update-github.ps1 "Switch to custom updater and installer"
powershell -NoProfile -ExecutionPolicy Bypass -File .\release.ps1 current -Wait
```

Use current only if the current tag is unused. For future updates or when the current tag already exists:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\update-github.ps1 "Describe your changes"
powershell -NoProfile -ExecutionPolicy Bypass -File .\release.ps1 patch -Wait
```

The release script validates public visibility and immutability before pushing a tag. GitHub Actions validates the source. Once SignPath is activated, its dedicated workflow builds and signs the app, uninstaller, and installer with independent manual approvals; the local release script retrieves the verified signed installer directly from SignPath, builds the ZIP/manifest, signs the manifest locally, uploads a draft, checks asset hashes, and publishes an immutable release. See [SignPath setup](docs/SIGNPATH-SETUP.md). Assets:
- Fixable-Setup.exe (unversioned public download; identical to the versioned installer)
- Fixable-Setup-vX.Y.Z.exe (compatibility copy, verified by previously installed clients)
- Fixable-vX.Y.Z.zip
- latest.json
- Release-note.md
- latest.json.sig (required for pinned update-signature releases)

For end-to-end testing, install the first custom release on a Windows VM, then publish a higher version and start the update inside Fixable. Failure to verify any metadata or download blocks installer launch. If the installer itself fails, the user may need to start Fixable manually or rerun the verified release; the updater does not force process termination or reboot Windows.

## Security notes
The Windows manifest is asInvoker. The normal UI runs with standard-user privileges; fixed privileged helpers request Windows UAC for selected repair, drive-health and update operations. Cleanup and repair actions are confined to specific backend commands rather than general elevated shell access. Do not expose the dev server to the network or develop from an untrusted folder. No automatic launch, server or telemetry. Automatic update checks read only official public GitHub release metadata while visible; user-initiated installation fetches the immutable release and verifies SHA-256 before launch. Do not deploy until Windows tests and real-system testing succeed. Settings and bounded activity history are stored in local WebView2 storage. Repair stdout/stderr are retained in memory until the next command; they are not uploaded.