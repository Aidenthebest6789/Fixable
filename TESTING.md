# Validation and Windows smoke test

## Run in the creation environment (Linux)
- npm ci/install and npm run build: PASS (TypeScript type-check and Vite production bundle).
- Rust stable 1.101.0, x86_64-pc-windows-msvc target: cargo check --locked --target x86_64-pc-windows-msvc --tests: PASS (using LLVM resource compiler). Cross-check emitted a GNU-host compiler warning; no Windows executable was linked.
- Portable production cleanup policy module: rustc --edition=2021 --test src/cleanup_policy.rs: 5 tests passed. Tests cover allowable temp extensions, cache name allowlist, age, root/traversal restrictions and metadata identity comparison.
- ZIP archives verified with zip CRC test. Generated dependencies, target directories and build output are excluded.
- The Windows-specific Rust tests were type-checked but not executed.

## Run on Windows 10/11
From a trusted local folder, open an **Administrator** PowerShell in VS Code.

```powershell
npm ci
npm run check
npm run build
cargo check --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo run
```

Tests create and remove only their own freshly named temporary fixtures. The Windows deletion tests cover changed documents, outside-root paths, a deliberately aged disposable .tmp file, cancellation, large-file matching and SHA-256 duplicate grouping. No actual system maintenance commands are run by tests.

Manual checklist:
1. Confirm app opens with UAC and the dashboard reports real CPU, RAM, volumes, network rates and disk rates (initial sample is suppressed). Minimize, observe Task Manager CPU, restore.
2. Run cleanup preview, cancel once, rerun. Test with an intentionally created disposable stale temp fixture only; select just that fixture. Confirm unselected files stay untouched. Verify locked and changed files are refused. Never select live data just for testing.
3. Run large files and duplicate search on a small test subfolder in Downloads; verify identical content with different filenames and same-length differing contents. Ensure no delete controls on Storage.
4. Test Startup with a disposable Run test entry and restore it afterward. Verify Windows Settings opens for native features, and processes cannot end Fixable or core Windows processes. Only end a test app with no unsaved work.
5. Check installed apps. Do not complete an uninstaller unless you actually intend removal.
6. Use read-only SFC verify, DISM CheckHealth, reagentc info, powercfg /a and network info first. Verify stdout and stderr, elapsed indicator, close protection and exit code. Do not test destructive repairs on production Windows or an unbacked-up drive.
7. Try light/dark/system theme, restart the app, verify history and preferences persist. Use the official public repository Aidenthebest6789/Fixable with two consecutive immutable stable releases and verify the cooldown, automatic check opt-out, correct version, download progress, SHA-256 verification, installation and relaunch. Check that active repairs prevent installation.
8. Build MSI-independent NSIS installer: npm run tauri build. Test installation/removal and launch on a clean Windows VM.
9. Task Manager: group Fixable and its WebView2 subprocesses. Measure average CPU and memory at dashboard idle, minimized idle and while explicitly scanning. The target is <1% idle CPU, not an established benchmark here.

## Important limits
This is source, not a tested Windows installer. No native Windows runtime behavior, elevated pipe output, live file deletion, MSI operations, registry changes, or CPU/RAM measurements were executed in the creation environment. WinRE bootrec is documented but not invoked. CHKDSK repair declines interactive dismount/reboot scheduling. Recycle Bin is previewed in Fixable and managed through native Windows. Third-party uninstall commands are deliberately not executed as admin. GitHub release checks are manual or automatic while visible. The manual ZIP remains available; the current in-app installation uses immutable release metadata and mandatory SHA-256. No claims of comparative performance against Microsoft PC Manager are made.

## Historical GitHub release integration validation
The updated frontend production build and Windows-target Rust test-code check passed. Six portable update-policy tests passed (newer versions, exact ZIP, wrong URL/name, incomplete assets, drafts and checksums). A disposable mock release run in PowerShell 7 exercised patch version synchronization, both lockfiles, TypeScript check, atomic push arguments, workflow waiting and ZIP-name confirmation using mocked Git/GitHub commands. The packaging script produced a valid ZIP and byte-verified a disposable test payload through its archive check. No real installer or GitHub release was created by these tests. The version checker validates the package, npm lock, Cargo manifest/lock and Tauri config. The earlier browser-only workflow was superseded by signed in-app updating. Native Windows installer generation and actual GitHub Actions publishing still need live end-to-end testing in the configured repository. No actual release or remote Git push was performed during development.

## Historical signed updater patch validation (superseded)
- TypeScript and Vite production build: PASS.
- Windows-target Rust type check (tests and examples): PASS; no Windows executable linked or executed.
- Seven portable update-policy tests and two operation-gate tests: PASS.
- Tauri CLI disposable key/artifact: actual signature verified; different announced version and modified artifact bytes rejected.
- PowerShell scripts parsed; unconfigured public-key guard correctly refused release.
- Not tested: real UAC/NSIS install and restart, real GitHub signing secret setup/publishing, or on-device download behavior. Test two successive signed releases in a Windows VM; manually install the first one, then update to the second through the app. No production keys or GitHub releases were created in this environment.
- Signed release packaging script tested using a disposable signed payload and the real verification utility; generated manifest URL, signature and copied installer bytes matched.
## Single-command Cargo patch (based on uploaded Fixable.zip)
- npm ci completed using the uploaded lockfile and existing dependencies, including the frontend API/updater packages.
- TypeScript/Vite production build and cached repeat: PASS.
- Cargo metadata resolves the root workspace and existing src-tauri/target path.
- Windows-target Rust tests/examples type-check with the embedded frontend and optional no-default-features dev build: PASS. No executable linked or run on Windows.
- Removing generated dist and rerunning Cargo regenerated the frontend; an incremental check passed.
- All four icon paths in the existing bundle config now exist. The restored version checker validates the new root Cargo.lock.
- Git push helper and the updated release script tested against a disposable local bare repository, with only URL inspection mocked: initial push, current-release dry run, patch version synchronization (0.1.0 to 0.1.1), and atomic version-tag push passed. No actual GitHub push or release was made.
- Test on Windows with cargo run, then close and rerun after editing the frontend. Production update installation still requires two immutable releases and a Windows runtime test.


## Custom updater and installer patch
- New production policy tests exercise immutable release requirements, required hashes, exact asset URL/name, duplicate and missing assets, invalid size, stable version/downgrade rules, manifest match and candidate changes.
- Windows-target Rust check, frontend build and npm lockfile validation performed in Linux.
- PowerShell scripts and workflow PowerShell blocks parsed. Package script exercised with a disposable non-executable payload and compared archived bytes and manifest hash.
- No real GitHub release, Inno Setup compilation, Windows installation, SmartScreen or automatic restart was tested in this environment. Verify installer build and migration on a Windows VM; test updating between two immutable releases and ensure tampered downloads, mutable releases and active repairs are refused. The old CLI signing workflow is superseded by the custom updater.
- Seven production update-policy tests executed successfully in a portable Rust test harness.
- The release command's immutable-repository preflight (mocked GitHub API), version bump, root lockfile synchronization and atomic tag push passed using a disposable local Git repository. No real GitHub account or release was modified.


## Beta branding and storage picker
- TypeScript check, production frontend build, and Windows-target Rust check including new storage preset test code: PASS.
- Node test harness with mocked DOM and IPC exercised the default Downloads preset, actual path forwarding, custom input validation, scan-time control disabling, and missing/failed preset fallback. Native Windows tests and visual WebView2 testing were not run.
- On Windows, verify the Beta tag and administrator note at normal and minimum window sizes in light and dark mode. Open Storage, switch presets, check the resolved folder path, select Custom and verify Scan now stays disabled until a nonblank path is entered. Scan a disposable Downloads test subfolder, cancel, and verify controls re-enable. Missing or linked presets should not be offered.
- Run from an already elevated PowerShell to avoid error 740. Launch normally from Explorer to confirm the expected Windows UAC prompt. Do not disable UAC.

## Embedded frontend and release-only regression checks

- Launch `cargo run`; edit a visible label and save. The running app must not change, even after navigation. Close and rerun Cargo to see local changes.
- Install a published release and open it from Start. Edit and build local source; the installed copy must remain unchanged. Push source without a tag and check again; no new version should appear.
- Publish a higher immutable stable tag. Check for updates: the page should show the new version without starting the installer. Select Install update to install it.
- A failed GitHub check must show its attempt time and an unavailable latest version. A debug build must never install an update.
- Verify Cargo outputs under src-tauri/target and the Inno Setup build can find the release executable.
- These new checks require Windows; they have not been executed in this patch environment.

## Branded installer, terms and maintenance regression tests

Use a disposable Windows VM with an administrator account, Inno Setup 6.3 or later, and WebView2. Review the draft terms before publishing. Run `npm ci`, then `.\build-installer.ps1` in the project root. This patch was statically checked on Linux; Inno Setup compilation and live Windows/UAC/repair tests remain required.

1. Install interactively. The welcome page should show the existing Fixable logo/artwork and the new layout. Continue to Terms of Service. Try checking the consent box before scrolling; it must reject acceptance. Try Next without acceptance; it must stay on the terms page. Scroll to END OF TERMS (also test Ctrl+End), check the box and continue. Cancel once before installing and confirm nothing is installed.
2. Finish a clean installation. Confirm no automatic launch or CreateProcess error 740. Launch Fixable normally from Start; approve Windows UAC when offered. Verify the app and maintenance shortcut exist and the logo/terms files and all three local recovery copies are installed in Program Files.
3. Close Fixable and choose **Fixable - Uninstall or Repair** from Start. Verify both options and Cancel. Cancel must leave Fixable installed. Choose Repair and confirm the healthy result. On a disposable VM, rename the installed fixable.exe, leaving its recovery copy intact, then repair. Verify the installed file's SHA-256 matches the original. Repeat for the terms and logo. Restore a damaged backup from a healthy main file as well.
4. On that VM only, corrupt or remove both copies of one file. Repair must report failure for that pair instead of copying unverified content, and provide the official installer link. Reinstall the official package to recover. Check that repair does not erase settings/history. Verify a running Fixable or another maintenance/installer process prevents overlapping maintenance.
5. Test a first update from the previous version via the unchanged in-app GitHub installer flow. The app closes, the new installer asks for terms acceptance, and Cancel must leave the old files untouched. Accept to install and test the existing in-app restart. Publish a subsequent version with identical terms; the silent update must not ask again. Change a line of the terms in a subsequent version; a new acceptance must be required. Test a fresh silent installation with no previous agreement; it must refuse rather than silently accept terms.
6. Choose Uninstall Fixable. Confirm the normal uninstall confirmation and progress window, removal of installed files/recovery copies and shortcuts, and no removal of user documents. Verify silent uninstall does not show the custom maintenance choice. Test Windows Settings uninstall separately; Windows controls the Settings/Start right-click route.
7. Verify the five published assets and their manifest using the existing pipeline; `Fixable-Setup.exe` and the versioned EXE must have identical SHA-256 hashes. Confirm the existing URL /releases/latest/download/Fixable-Setup.exe downloads the latest published version. Test 100%, 125%, 150% display scaling and keyboard-only consent and maintenance controls.

## Single-name installer and public release notes

1. Run `node scripts/version.mjs` to read the synchronized project version. Run `.\build-installer.ps1` twice without deleting the output directory. Each successful build should output just one EXE (Fixable-Setup.exe) and the current version ZIP, latest.json and Release note.md. Old generated versioned EXEs and ZIPs must disappear, unrelated files remain, and the installer version resource and Setup version match the project version.
2. Put a harmless test file in release-dist and simulate a failed compile. Confirm the previous successful generated assets and the test file are unchanged. If an old output file is locked, verify the replacement stops without silently discarding the previous build.
3. Inspect the manual ZIP; it must contain Fixable-Setup.exe, INSTALL.txt and Release note.md. Compare all three archived payloads against the originals. The manifest still targets the version-specific compatibility EXE staged by GitHub Actions, and the compatibility EXE must have identical bytes to Fixable-Setup.exe.
4. Change Release note.md only and rebuild. Open Software updates offline and confirm the text is embedded, including after a failed check. Publish a new stable version and verify that both the GitHub release description and the newer-version notes in Fixable show the contents of the edited file, not generated compare links. A nonempty release-note file is required by the release scripts.
5. Test the permanent public latest-download URL in a signed-out browser on a separate Windows PC/VM without Node.js, Rust, GitHub CLI or the source project. Install and launch normally, then test a subsequent update from an older installed version; the legacy asset and manifest must still pass the existing SHA-256 and immutable-release requirements. No real Windows installer or remote publication was performed in the patch environment.

Patch checks performed: the project version checker returned 0.1.4, npm ci completed, TypeScript checking and the Vite production build passed, and changing only Release note.md invalidated the frontend fingerprint. A release-note rendering harness passed installed/offline, same-version, newer-version and missing-note cases, with HTML escaping verified. The workflow YAML parsed and its notes-file and legacy asset wiring were checked. Native PowerShell/Inno Setup execution, a clean Windows installation, and live GitHub publication still require testing.