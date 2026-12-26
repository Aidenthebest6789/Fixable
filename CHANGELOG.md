# Changelog

## Unreleased — beta branding and storage picker
- Added a Beta badge and administrator-permissions note to sidebar branding.
- Added validated Downloads (recommended), Desktop and Documents presets, plus a custom path option for read-only storage scans.
- Prevented blank custom paths from silently selecting a different scan location. Folder choices and scan parameters are disabled during an active scan.
- Retained Windows administrator elevation and UAC protection.

## Unreleased — custom updater and installer
- Replaced the Tauri signing plugin with a keyless-setup custom updater using official immutable GitHub release metadata and mandatory SHA-256 verification.
- New Fixable-branded Inno Setup wizard, Start menu and optional desktop shortcut, no autostart.
- Protected install staging, single-instance guard, no forced close, and relaunch after successful update.
- GitHub workflow builds and validates the Inno installer, manual ZIP and checksum manifest without signing secrets.
- Earlier signed NSIS installs require a one-time manual migration.

## Unreleased — single-command development
- Run Fixable from the project root with cargo run; the frontend builds and embeds automatically with a content-based cache.
- New update-github.ps1 command and VS Code tasks for pushing source without publishing a release.
- Root Cargo workspace preserves the original target paths and signed release flow.
- Restored the missing version validator and configured PNG icon assets.

## Unreleased — signed in-app updates
- Redesigned Software updates with installed/latest versions, stable channel, platform, last check, download size and release notes.
- One-click signed installer download, live progress, verification and Windows installer restart; no browser download required.
- Maintenance-operation guard prevents installs during active scans, cleanup and repairs.
- Strict version-bound signatures, size limits, official GitHub asset URLs, optional SHA-256, no downgrades.
- One-time signing setup; release workflow verifies and publishes the signed installer, signature and manifest alongside the manual ZIP.
- Automatic visible-window checks remain read-only; user chooses when to install.

## 0.1.0
- Orange and navy Fixable desktop interface with supplied branding.
- Real CPU, RAM, network and volume monitoring; minimized-window pause.
- On-demand safe cleanup preview, SHA-256 duplicate detection, large-file results and cancellation.
- Startup Run-key management, process sampling and installed desktop apps.
- Allowlisted SFC, DISM, CHKDSK, REAgentC, DNS, power and driver commands with captured output.
- Windows settings shortcuts, offline recovery guidance, appearance preferences and local activity log.
- Manual GitHub stable release checker and Windows CI/NSIS release workflow.